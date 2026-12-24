//! Dynamic work-stealing segment planner for multi-connection downloads.
//!
//! Pure state machine with no network or disk I/O.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Split boundaries align to 4 KiB pages for clean random-access disk writes.
pub const SEGMENT_ALIGN: u64 = 4096;

/// Smallest half allowed when splitting an active segment (2 MiB).
pub const DEFAULT_MIN_SPLIT: u64 = 2 * 1024 * 1024;

/// Grace period before an idle worker preempts another that has not received its first byte.
pub const DEFAULT_PREEMPT_AFTER: Duration = Duration::from_secs(6);

/// Grace period before an idle worker preempts a stalled mid-stream connection.
pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(18);

/// Persisted segment state inside `.asgard-state.json` (inclusive `end`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SegmentState {
    pub id: usize,
    pub start: u64,
    /// Inclusive end byte offset.
    pub end: u64,
    pub downloaded: u64,
}

impl SegmentState {
    pub fn total_len(&self) -> u64 {
        self.end - self.start + 1
    }

    pub fn is_complete(&self) -> bool {
        self.downloaded >= self.total_len()
    }

    pub fn next_offset(&self) -> u64 {
        self.start + self.downloaded
    }
}

/// Progress snapshot for a single segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentProgress {
    pub start: u64,
    pub downloaded: u64,
    /// Exclusive end byte offset.
    pub end: u64,
    pub active: bool,
}

/// Half-open `[from, to)` byte range assigned to a download worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentAssignment {
    pub from: u64,
    pub to: u64,
}

/// Reservation outcome returned by [`SegmentPlanner::claim`] before writing to disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimResult {
    /// Worker may write up to this many bytes at the claimed offset (clamped if split).
    Granted(u64),
    /// Segment has reached its current boundary cleanly.
    Finished,
    /// Segment ownership was reassigned or preempted; stop writing immediately.
    Lost,
}

#[derive(Debug, Clone)]
struct LiveSegment {
    start: u64,
    cursor: u64,
    reserved: u64,
    end: u64,
    worker: Option<u32>,
    receiving: bool,
    assigned_at: Option<Instant>,
    last_progress_at: Option<Instant>,
}

impl LiveSegment {
    fn with_cursor(start: u64, cursor: u64, end: u64) -> Self {
        Self {
            start,
            cursor,
            reserved: cursor,
            end,
            worker: None,
            receiving: false,
            assigned_at: None,
            last_progress_at: None,
        }
    }

    fn unclaimed(&self) -> u64 {
        self.end.saturating_sub(self.reserved)
    }

    fn remaining_uncommitted(&self) -> u64 {
        self.end.saturating_sub(self.cursor)
    }

    fn is_complete(&self) -> bool {
        self.cursor >= self.end
    }

    fn assign_to(&mut self, worker_id: u32, now: Instant) -> SegmentAssignment {
        self.reserved = self.cursor;
        self.worker = Some(worker_id);
        self.receiving = false;
        self.assigned_at = Some(now);
        self.last_progress_at = None;
        SegmentAssignment {
            from: self.cursor,
            to: self.end,
        }
    }

    fn clear_owner(&mut self) {
        self.worker = None;
        self.receiving = false;
        self.assigned_at = None;
        self.last_progress_at = None;
    }

    fn is_stalled(&self, now: Instant, preempt_after: Duration, stall_timeout: Duration) -> bool {
        if self.worker.is_none() || self.is_complete() {
            return false;
        }
        if !self.receiving {
            return self
                .assigned_at
                .is_some_and(|t| now.saturating_duration_since(t) >= preempt_after);
        }
        self.last_progress_at
            .is_some_and(|t| now.saturating_duration_since(t) >= stall_timeout)
    }
}

/// Coordinates dynamic segment splitting, work stealing, and stall preemption across workers.
#[derive(Debug, Clone)]
pub struct SegmentPlanner {
    total_size: u64,
    min_split: u64,
    preempt_after: Duration,
    stall_timeout: Duration,
    segs: Vec<LiveSegment>,
}

impl SegmentPlanner {
    /// Creates a planner starting with a single `[0, total_size)` segment.
    pub fn new(total_size: u64, min_split: u64) -> Self {
        let segs = if total_size == 0 {
            Vec::new()
        } else {
            vec![LiveSegment::with_cursor(0, 0, total_size)]
        };
        Self {
            total_size,
            min_split: min_split.max(SEGMENT_ALIGN),
            preempt_after: DEFAULT_PREEMPT_AFTER,
            stall_timeout: DEFAULT_STALL_TIMEOUT,
            segs,
        }
    }

    /// Reconstructs planner state if `saved` contiguously tiles `[0, total_size)`.
    pub fn from_saved(total_size: u64, min_split: u64, saved: &[SegmentState]) -> Option<Self> {
        if total_size == 0 {
            return saved.is_empty().then(|| Self::new(0, min_split));
        }
        if saved.is_empty() {
            return None;
        }

        let mut expect = 0u64;
        let mut segs = Vec::with_capacity(saved.len());
        for s in saved {
            if s.start != expect || s.end < s.start {
                return None;
            }
            let exclusive_end = s.end.checked_add(1)?;
            let downloaded = s.downloaded.min(exclusive_end - s.start);
            segs.push(LiveSegment::with_cursor(
                s.start,
                s.start + downloaded,
                exclusive_end,
            ));
            expect = exclusive_end;
        }

        if expect != total_size {
            return None;
        }

        Some(Self {
            total_size,
            min_split: min_split.max(SEGMENT_ALIGN),
            preempt_after: DEFAULT_PREEMPT_AFTER,
            stall_timeout: DEFAULT_STALL_TIMEOUT,
            segs,
        })
    }

    pub fn set_preempt_after(&mut self, duration: Duration) {
        self.preempt_after = duration;
    }

    pub fn set_stall_timeout(&mut self, duration: Duration) {
        self.stall_timeout = duration;
    }

    /// Exports current committed offsets in `.asgard-state.json` format.
    pub fn to_saved(&self) -> Vec<SegmentState> {
        self.segs
            .iter()
            .enumerate()
            .map(|(id, seg)| SegmentState {
                id,
                start: seg.start,
                end: seg.end - 1,
                downloaded: seg.cursor.saturating_sub(seg.start),
            })
            .collect()
    }

    pub fn snapshot(&self) -> Vec<SegmentProgress> {
        self.segs
            .iter()
            .map(|seg| SegmentProgress {
                start: seg.start,
                downloaded: seg.cursor.saturating_sub(seg.start),
                end: seg.end,
                active: seg.worker.is_some() && !seg.is_complete(),
            })
            .collect()
    }

    pub fn downloaded_bytes(&self) -> u64 {
        self.segs
            .iter()
            .map(|seg| seg.cursor.saturating_sub(seg.start))
            .sum()
    }

    pub fn is_complete(&self) -> bool {
        self.segs.iter().all(LiveSegment::is_complete)
    }

    /// Assigns work by picking an unassigned segment, preempting a stalled worker,
    /// or splitting the largest remaining unclaimed tail on a 4 KiB boundary.
    pub fn assign(&mut self, worker_id: u32, now: Instant) -> Option<SegmentAssignment> {
        self.release(worker_id);
        if let Some(assignment) = self.pick_unassigned(worker_id, now) {
            return Some(assignment);
        }
        if let Some(assignment) = self.pick_stalled(worker_id, now) {
            return Some(assignment);
        }
        self.split_largest_tail(worker_id, now)
    }

    fn pick_unassigned(&mut self, worker_id: u32, now: Instant) -> Option<SegmentAssignment> {
        let seg = self
            .segs
            .iter_mut()
            .find(|s| s.worker.is_none() && !s.is_complete())?;
        Some(seg.assign_to(worker_id, now))
    }

    fn pick_stalled(&mut self, worker_id: u32, now: Instant) -> Option<SegmentAssignment> {
        let preempt_after = self.preempt_after;
        let stall_timeout = self.stall_timeout;
        let idx = self
            .segs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_stalled(now, preempt_after, stall_timeout))
            .max_by_key(|(_, s)| s.remaining_uncommitted())
            .map(|(idx, _)| idx)?;
        Some(self.segs[idx].assign_to(worker_id, now))
    }

    fn split_largest_tail(&mut self, worker_id: u32, now: Instant) -> Option<SegmentAssignment> {
        let idx = self
            .segs
            .iter()
            .enumerate()
            .filter(|(_, s)| s.unclaimed() >= self.min_split.saturating_mul(2))
            .max_by_key(|(_, s)| s.unclaimed())
            .map(|(idx, _)| idx)?;

        let (reserved, old_end, unclaimed) = {
            let seg = &self.segs[idx];
            (seg.reserved, seg.end, seg.unclaimed())
        };
        let split_at = aligned_split_point(reserved, old_end, unclaimed, self.min_split)?;

        self.segs[idx].end = split_at;
        let mut right = LiveSegment::with_cursor(split_at, split_at, old_end);
        let assignment = right.assign_to(worker_id, now);
        self.segs.insert(idx + 1, right);
        Some(assignment)
    }

    /// Reserves up to `wanted` bytes at `offset` for `worker_id` before writing to disk.
    pub fn claim(&mut self, worker_id: u32, offset: u64, wanted: u64, now: Instant) -> ClaimResult {
        let Some(seg) = self
            .segs
            .iter_mut()
            .find(|s| s.worker == Some(worker_id) && s.reserved == offset)
        else {
            return ClaimResult::Lost;
        };

        let avail = seg.end.saturating_sub(seg.reserved);
        if avail == 0 {
            seg.clear_owner();
            return ClaimResult::Finished;
        }

        let granted = wanted.min(avail);
        seg.reserved += granted;
        seg.receiving = true;
        seg.last_progress_at = Some(now);
        ClaimResult::Granted(granted)
    }

    /// Commits `len` written bytes starting at `offset` for `worker_id`.
    pub fn commit(&mut self, worker_id: u32, offset: u64, len: u64) -> bool {
        let Some(seg) = self
            .segs
            .iter_mut()
            .find(|s| s.worker == Some(worker_id) && s.cursor == offset)
        else {
            return false;
        };

        seg.cursor = (seg.cursor + len).min(seg.end);
        if seg.reserved < seg.cursor {
            seg.reserved = seg.cursor;
        }
        if seg.cursor >= seg.end {
            seg.clear_owner();
        }
        true
    }

    /// Releases any active segment owned by `worker_id` so another worker can resume it.
    pub fn release(&mut self, worker_id: u32) {
        for seg in &mut self.segs {
            if seg.worker == Some(worker_id) {
                seg.reserved = seg.cursor;
                seg.clear_owner();
            }
        }
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }
}

fn aligned_split_point(reserved: u64, old_end: u64, unclaimed: u64, min_split: u64) -> Option<u64> {
    let raw_mid = reserved + unclaimed / 2;
    let aligned_down = raw_mid & !(SEGMENT_ALIGN - 1);
    let aligned_up = (raw_mid.saturating_add(SEGMENT_ALIGN - 1)) & !(SEGMENT_ALIGN - 1);

    let split_at = if aligned_down >= reserved + min_split
        && old_end.saturating_sub(aligned_down) >= min_split
    {
        aligned_down
    } else if aligned_up >= reserved + min_split && old_end.saturating_sub(aligned_up) >= min_split
    {
        aligned_up
    } else {
        raw_mid
    };

    (split_at > reserved && split_at < old_end).then_some(split_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_largest_tail_and_prevents_overlap() {
        let t0 = Instant::now();
        let total = 20 * 1024 * 1024;
        let min_split = 2 * 1024 * 1024;
        let mut planner = SegmentPlanner::new(total, min_split);

        let a0 = planner.assign(0, t0).expect("worker 0 assignment");
        assert_eq!(a0, SegmentAssignment { from: 0, to: total });

        let chunk = 2 * 1024 * 1024;
        assert_eq!(planner.claim(0, 0, chunk, t0), ClaimResult::Granted(chunk));
        assert!(planner.commit(0, 0, chunk));

        let a1 = planner.assign(1, t0).expect("worker 1 split assignment");
        assert_eq!(a1.from % SEGMENT_ALIGN, 0);
        assert_eq!(a1.from, 11 * 1024 * 1024);
        assert_eq!(a1.to, total);

        let rem0 = 9 * 1024 * 1024;
        assert_eq!(
            planner.claim(0, chunk, rem0 + 4096, t0),
            ClaimResult::Granted(rem0)
        );
        assert!(planner.commit(0, chunk, rem0));
        assert_eq!(planner.claim(0, a1.from, 1024, t0), ClaimResult::Lost);
        assert_eq!(planner.downloaded_bytes(), rem0 + chunk);
    }

    #[test]
    fn preempts_non_receiving_and_stalled_workers() {
        let t0 = Instant::now();
        let total = 3 * 1024 * 1024;
        let mut planner = SegmentPlanner::new(total, 2 * 1024 * 1024);
        planner.set_preempt_after(Duration::from_secs(5));
        planner.set_stall_timeout(Duration::from_secs(10));

        assert!(planner.assign(0, t0).is_some());
        assert!(planner.assign(1, t0 + Duration::from_secs(2)).is_none());

        let takeover = planner
            .assign(1, t0 + Duration::from_secs(6))
            .expect("preempt slow start");
        assert_eq!(takeover, SegmentAssignment { from: 0, to: total });
        assert_eq!(
            planner.claim(0, 0, 1024, t0 + Duration::from_secs(6)),
            ClaimResult::Lost
        );

        assert_eq!(
            planner.claim(1, 0, 4096, t0 + Duration::from_secs(7)),
            ClaimResult::Granted(4096)
        );
        assert!(planner.commit(1, 0, 4096));

        let rescue = planner
            .assign(2, t0 + Duration::from_secs(18))
            .expect("preempt stalled stream");
        assert_eq!(
            rescue,
            SegmentAssignment {
                from: 4096,
                to: total
            }
        );
        assert_eq!(
            planner.claim(1, 4096, 4096, t0 + Duration::from_secs(18)),
            ClaimResult::Lost
        );
    }

    #[test]
    fn saved_state_roundtrips_without_gaps() {
        let t0 = Instant::now();
        let total = 16 * 1024 * 1024;
        let mut planner = SegmentPlanner::new(total, 2 * 1024 * 1024);
        let _ = planner.assign(0, t0).expect("assign 0");
        assert_eq!(planner.claim(0, 0, 4096, t0), ClaimResult::Granted(4096));
        assert!(planner.commit(0, 0, 4096));
        let _ = planner.assign(1, t0).expect("assign 1");

        let saved = planner.to_saved();
        let restored =
            SegmentPlanner::from_saved(total, 2 * 1024 * 1024, &saved).expect("valid saved state");
        assert_eq!(restored.downloaded_bytes(), 4096);
        assert_eq!(restored.to_saved(), saved);
        assert!(!restored.is_complete());
    }
}
