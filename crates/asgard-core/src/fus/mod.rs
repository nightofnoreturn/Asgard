//! Async HTTP client for the firmware update server (FUS) protocol.

pub mod resolve;

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::Client;
use reqwest::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_LENGTH, COOKIE, HeaderMap, HeaderValue, USER_AGENT,
};

use crate::catalog::BinaryFileInfo;
use crate::crypto::{decrypt_nonce, md5_hex};
use crate::error::{AsgardError, Result};
use crate::xml::{
    SmartBinaryInfo, create_binary_inform, create_binary_init, create_history_request,
    extract_fus_status, parse_binary_inform, parse_history_infos,
};
pub use resolve::resolve_binary_with_fallback;

const FUS_API_BASE: &str = "https://neofussvr.sslcs.cdngc.net";
const FUS_CLOUD_BASE: &str = "http://cloud-neofussvr.samsungmobile.com";

/// Protocol flavor used when communicating with FUS endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FusMode {
    Modern,
    Legacy,
}

impl FusMode {
    pub fn is_legacy(self) -> bool {
        matches!(self, Self::Legacy)
    }

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::Modern => "SMART 2.0",
            Self::Legacy => "Kiss2.0_FUS",
        }
    }

    fn generate_nonce_endpoint(self) -> &'static str {
        match self {
            Self::Modern => "NF_SmartDownloadGenerateNonce.do",
            Self::Legacy => "NF_DownloadGenerateNonce.do",
        }
    }

    fn binary_inform_endpoint(self) -> &'static str {
        match self {
            Self::Modern => "NF_SmartDownloadBinaryInform.do",
            Self::Legacy => "NF_DownloadBinaryInform.do",
        }
    }

    fn binary_init_endpoint(self) -> &'static str {
        match self {
            Self::Modern => "NF_SmartDownloadBinaryInitForMass.do",
            Self::Legacy => "NF_DownloadBinaryInitForMass.do",
        }
    }

    fn download_endpoint(self) -> &'static str {
        match self {
            Self::Modern => "NF_SmartDownloadBinaryForMass.do",
            Self::Legacy => "NF_DownloadBinaryForMass.do",
        }
    }
}

/// Authenticated CDN URL and request headers for downloading a firmware archive.
#[derive(Debug, Clone)]
pub struct PreparedDownload {
    pub url: String,
    pub auth_header: String,
    pub user_agent: &'static str,
}

/// Stateful async client holding the active FUS nonce, signature, and cookies.
#[derive(Debug, Clone)]
pub struct FusClient {
    http: Client,
    mode: FusMode,
    nonce: String,
    auth: String,
    cookies: BTreeMap<String, String>,
}

impl FusClient {
    pub fn new(mode: FusMode) -> Result<Self> {
        let http = Client::builder()
            .http1_only()
            .connect_timeout(Duration::from_secs(30))
            .tcp_keepalive(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()?;
        Ok(Self {
            http,
            mode,
            nonce: String::new(),
            auth: String::new(),
            cookies: BTreeMap::new(),
        })
    }

    pub fn mode(&self) -> FusMode {
        self.mode
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn download_url(&self, remote_path: &str, file_name: &str) -> String {
        format!(
            "{FUS_CLOUD_BASE}/{}?file={remote_path}{file_name}",
            self.mode.download_endpoint()
        )
    }

    pub async fn ensure_nonce(&mut self) -> Result<&str> {
        if self.nonce.is_empty() {
            self.generate_nonce().await?;
        }
        Ok(&self.nonce)
    }

    pub async fn generate_nonce(&mut self) -> Result<()> {
        let (status, body) = self
            .send_fus_request(self.mode.generate_nonce_endpoint(), "", None)
            .await?;
        if self.nonce.is_empty() || self.auth.is_empty() {
            let preview: String = body.chars().take(300).collect();
            return Err(AsgardError::Crypto(format!(
                "FUS server did not return a valid NONCE header (HTTP {status}): {preview}"
            )));
        }
        Ok(())
    }

    pub fn build_auth_header(&self, signature: Option<&str>) -> String {
        if let Some(sig) = signature.filter(|s| !s.trim().is_empty()) {
            let a = md5_hex(format!("auth:{}:00000001", self.nonce).as_bytes());
            let b = md5_hex(format!("interface:{sig}").as_bytes());
            let sig_hash = md5_hex(format!("{a}:FUS:{b}").as_bytes());
            format!(
                "FUS nonce=\"{}\", signature=\"{sig_hash}\", nc=\"00000001\", \
                 type=\"auth\", realm=\"interface\"",
                self.nonce
            )
        } else {
            format!(
                "FUS nonce=\"{}\", signature=\"{}\", nc=\"\", type=\"\", realm=\"\"",
                self.nonce, self.auth
            )
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn consume_response_headers(&mut self, headers: &HeaderMap) {
        if let Some(raw_nonce) = headers.get("nonce").and_then(|v| v.to_str().ok()) {
            let truncated: String = raw_nonce.trim().chars().take(16).collect();
            if let Ok(new_auth) = decrypt_nonce(&truncated) {
                self.nonce = truncated;
                self.auth = new_auth;
            }
        }
        for val in headers.get_all("set-cookie") {
            if let Ok(cookie_str) = val.to_str()
                && let Some((name, value)) = cookie_str
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .split_once('=')
            {
                let (name, value) = (name.trim(), value.trim());
                if !name.is_empty() {
                    self.cookies.insert(name.to_owned(), value.to_owned());
                }
            }
        }
    }

    async fn post_raw(
        &mut self,
        endpoint: &str,
        body_data: &str,
        signature: Option<&str>,
    ) -> Result<(u16, String)> {
        if self.nonce.is_empty() {
            self.generate_nonce().await?;
        }
        self.send_fus_request(endpoint, body_data, signature).await
    }

    async fn send_fus_request(
        &mut self,
        endpoint: &str,
        body_data: &str,
        signature: Option<&str>,
    ) -> Result<(u16, String)> {
        let mut req = self
            .http
            .post(format!("{FUS_API_BASE}/{endpoint}"))
            .header(AUTHORIZATION, self.build_auth_header(signature))
            .header(USER_AGENT, self.mode.user_agent())
            .header(CONTENT_LENGTH, body_data.len().to_string())
            .body(body_data.to_owned());

        let cookie = self.cookie_header();
        if !cookie.is_empty() {
            req = req.header(COOKIE, cookie);
        }

        let response = req.send().await?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let text = response.text().await?;
        self.consume_response_headers(&headers);
        Ok((status, text))
    }

    pub async fn fetch_smart_history(
        &mut self,
        model: &str,
        region: &str,
    ) -> Result<Vec<SmartBinaryInfo>> {
        self.ensure_nonce().await?;
        let req_xml = create_history_request(model, region);
        let (status, body) = self
            .post_raw("SmartHistory.do", &req_xml, Some(model))
            .await?;
        if status == 401 || extract_fus_status(&body).as_deref() == Some("401") {
            self.generate_nonce().await?;
            let (_, retry_body) = self
                .post_raw("SmartHistory.do", &req_xml, Some(model))
                .await?;
            return Ok(parse_history_infos(&retry_body));
        }
        Ok(parse_history_infos(&body))
    }

    pub async fn fetch_version_xml_raw(&self, model: &str, region: &str) -> Result<Option<String>> {
        let url = format!(
            "https://fota-cloud-dn.ospserver.net:443/firmware/{region}/{model}/version.xml"
        );
        let response = self
            .http
            .get(url)
            .header(USER_AGENT, "Kiss2.0_FUS")
            .send()
            .await?;
        if !response.status().is_success() {
            return Ok(None);
        }
        let bytes = response.bytes().await?;
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    pub async fn retrieve_binary_info(
        &mut self,
        fw: &str,
        model: &str,
        region: &str,
        imei_list: &[String],
        allow_mismatch: bool,
    ) -> Result<BinaryFileInfo> {
        let fw_upper = fw.trim().to_ascii_uppercase();
        let model = model.trim().to_ascii_uppercase();
        let region = region.trim().to_ascii_uppercase();
        let fallback = [String::new()];
        let candidates = if imei_list.is_empty() {
            &fallback[..]
        } else {
            imei_list
        };
        let mut last_err = None;

        for (idx, imei) in candidates.iter().enumerate() {
            if idx > 0 && idx % 10 == 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            for attempt in 0..2 {
                let nonce = self.ensure_nonce().await?.to_owned();
                let req_xml = create_binary_inform(
                    &fw_upper,
                    &model,
                    &region,
                    &nonce,
                    imei,
                    self.mode.is_legacy(),
                );
                let endpoint = self.mode.binary_inform_endpoint();
                let (status, body) = self.post_raw(endpoint, &req_xml, None).await?;
                if status == 401 || extract_fus_status(&body).as_deref() == Some("401") {
                    if attempt == 0 {
                        self.generate_nonce().await?;
                        continue;
                    }
                    return Err(AsgardError::Unauthorized);
                }
                if !(200..300).contains(&status) {
                    return Err(AsgardError::HttpStatus { status, body });
                }
                match parse_binary_inform(&body, &fw_upper, &model, &region, allow_mismatch) {
                    Ok(info) => return Ok(info),
                    Err(AsgardError::InvalidImeiOrSerial) => {
                        last_err = Some(AsgardError::InvalidImeiOrSerial);
                        break;
                    }
                    Err(err) => return Err(err),
                }
            }
        }
        Err(last_err.unwrap_or(AsgardError::InvalidImeiOrSerial))
    }

    pub async fn prepare_download(
        &mut self,
        info: &BinaryFileInfo,
        region: &str,
        force_refresh_nonce: bool,
    ) -> Result<PreparedDownload> {
        if force_refresh_nonce || self.nonce.is_empty() {
            self.generate_nonce().await?;
        }
        let endpoint = self.mode.binary_init_endpoint();
        for attempt in 0..2 {
            let nonce = self.ensure_nonce().await?.to_owned();
            let req_xml = create_binary_init(
                &info.file_name,
                &nonce,
                info.fw_ver.as_deref(),
                info.model_type.as_deref(),
                region,
                self.mode.is_legacy(),
            );
            let (status, body) = self.post_raw(endpoint, &req_xml, None).await?;
            if status == 401 || extract_fus_status(&body).as_deref() == Some("401") {
                if attempt == 0 {
                    self.generate_nonce().await?;
                    continue;
                }
                return Err(AsgardError::Unauthorized);
            }
            break;
        }
        Ok(PreparedDownload {
            url: self.download_url(&info.path, &info.file_name),
            auth_header: self.build_auth_header(None),
            user_agent: self.mode.user_agent(),
        })
    }

    pub fn cdn_headers(prepared: &PreparedDownload) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&prepared.auth_header)
                .map_err(|e| AsgardError::Crypto(format!("invalid auth header: {e}")))?,
        );
        headers.insert(USER_AGENT, HeaderValue::from_static(prepared.user_agent));
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        Ok(headers)
    }
}
