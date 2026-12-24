//! High-level firmware binary resolution with Modern-to-Legacy fallback.

use crate::catalog::{BinaryFileInfo, ImeiDb};
use crate::error::{AsgardError, Result};
use crate::fus::{FusClient, FusMode};

/// Resolves binary metadata using `Modern` first, falling back to `Legacy` with IMEIs on failure.
pub async fn resolve_binary_with_fallback(
    fw: &str,
    model: &str,
    region: &str,
    custom_imei: Option<&str>,
    imei_db: &ImeiDb,
    allow_mismatch: bool,
) -> Result<(FusClient, BinaryFileInfo)> {
    let mut modern = FusClient::new(FusMode::Modern)?;
    match modern
        .retrieve_binary_info(fw, model, region, &[], allow_mismatch)
        .await
    {
        Ok(info) => Ok((modern, info)),
        Err(err @ AsgardError::VersionMismatch { .. }) => Err(err),
        Err(_) => {
            let mut candidates = Vec::new();
            if let Some(raw) = custom_imei {
                for item in raw.split(['\n', ';']) {
                    let s = item.trim();
                    if !s.is_empty() {
                        candidates.push(s.to_owned());
                    }
                }
            }
            for fallback in imei_db.imeis_for_model(model) {
                if !candidates.contains(&fallback) {
                    candidates.push(fallback);
                }
            }
            let mut legacy = FusClient::new(FusMode::Legacy)?;
            let info = legacy
                .retrieve_binary_info(fw, model, region, &candidates, allow_mismatch)
                .await?;
            Ok((legacy, info))
        }
    }
}
