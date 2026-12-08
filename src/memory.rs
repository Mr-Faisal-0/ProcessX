use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryError {
    InvalidConfig(String),
    OutOfMemory {
        requested_kb: usize,
        available_kb: usize,
    },
    AlreadyAllocated(u32),
    ProcessNotAllocated(u32),
    AddressOutOfBounds {
        pid: u32,
        virtual_addr_kb: usize,
        limit_kb: usize,
    },
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MemoryError::InvalidConfig(msg) => write!(f, "Invalid memory config: {msg}"),
            MemoryError::OutOfMemory {
                requested_kb,
                available_kb,
            } => write!(
                f,
                "Out of memory: requested {requested_kb} KB, available {available_kb} KB"
            ),
            MemoryError::AlreadyAllocated(pid) => {
                write!(f, "Process PID {pid} already has allocated memory")
            }
            MemoryError::ProcessNotAllocated(pid) => {
                write!(f, "Process PID {pid} has no allocated memory")
            }
            MemoryError::AddressOutOfBounds {
                pid,
                virtual_addr_kb,
                limit_kb,
            } => write!(
                f,
                "Segmentation fault for PID {pid}: virtual address {virtual_addr_kb} KB >= limit {limit_kb} KB"
            ),
        }
    }
}

impl std::error::Error for MemoryError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageAllocation {
    pub pid: u32,
    pub process_name: String,
    pub requested_kb: usize,
    pub allocated_kb: usize,
    pub internal_fragmentation_kb: usize,
    /// Virtual page index -> physical frame index
    pub page_table: HashMap<usize, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryStats {
    pub total_ram_kb: usize,
    pub page_size_kb: usize,
    pub total_frames: usize,
    pub used_frames: usize,
    pub free_frames: usize,
    pub used_kb: usize,
    pub free_kb: usize,
    pub internal_fragmentation_kb: usize,
    pub utilization_pct: f64,
}

/// Paged physical memory simulator dividing RAM into fixed-size frames.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PagingMemoryManager {
    total_ram_kb: usize,
    page_size_kb: usize,
    frames: Vec<Option<u32>>,
    allocations: HashMap<u32, PageAllocation>,
}

impl PagingMemoryManager {
    pub fn new(total_ram_kb: usize, page_size_kb: usize) -> Result<Self, MemoryError> {
        if total_ram_kb == 0 || page_size_kb == 0 || !total_ram_kb.is_multiple_of(page_size_kb) {
            return Err(MemoryError::InvalidConfig(format!(
                "total_ram_kb ({total_ram_kb}) must be a positive multiple of page_size_kb ({page_size_kb})"
            )));
        }
        let frame_count = total_ram_kb / page_size_kb;
        Ok(Self {
            total_ram_kb,
            page_size_kb,
            frames: vec![None; frame_count],
            allocations: HashMap::new(),
        })
    }

    pub fn allocate(
        &mut self,
        pid: u32,
        process_name: impl Into<String>,
        requested_kb: usize,
    ) -> Result<PageAllocation, MemoryError> {
        if requested_kb == 0 {
            return Err(MemoryError::InvalidConfig(
                "Requested memory must be > 0 KB".to_string(),
            ));
        }
        if self.allocations.contains_key(&pid) {
            return Err(MemoryError::AlreadyAllocated(pid));
        }

        let pages_needed = requested_kb.div_ceil(self.page_size_kb);
        let free_indices: Vec<usize> = self
            .frames
            .iter()
            .enumerate()
            .filter_map(|(idx, owner)| if owner.is_none() { Some(idx) } else { None })
            .take(pages_needed)
            .collect();

        if free_indices.len() < pages_needed {
            let free_frames = self.frames.iter().filter(|f| f.is_none()).count();
            return Err(MemoryError::OutOfMemory {
                requested_kb,
                available_kb: free_frames * self.page_size_kb,
            });
        }

        let mut page_table = HashMap::with_capacity(pages_needed);
        for (vpage, frame) in free_indices.into_iter().enumerate() {
            self.frames[frame] = Some(pid);
            page_table.insert(vpage, frame);
        }

        let allocated_kb = pages_needed * self.page_size_kb;
        let alloc = PageAllocation {
            pid,
            process_name: process_name.into(),
            requested_kb,
            allocated_kb,
            internal_fragmentation_kb: allocated_kb - requested_kb,
            page_table,
        };
        self.allocations.insert(pid, alloc.clone());
        Ok(alloc)
    }

    pub fn deallocate(&mut self, pid: u32) -> Result<usize, MemoryError> {
        let alloc = self
            .allocations
            .remove(&pid)
            .ok_or(MemoryError::ProcessNotAllocated(pid))?;
        for frame in self.frames.iter_mut() {
            if *frame == Some(pid) {
                *frame = None;
            }
        }
        Ok(alloc.allocated_kb)
    }

    /// Translates a virtual byte/KB offset to `(physical_frame, offset_in_frame, physical_addr_kb)`.
    pub fn translate_address(
        &self,
        pid: u32,
        virtual_addr_kb: usize,
    ) -> Result<(usize, usize, usize), MemoryError> {
        let alloc = self
            .allocations
            .get(&pid)
            .ok_or(MemoryError::ProcessNotAllocated(pid))?;
        if virtual_addr_kb >= alloc.requested_kb {
            return Err(MemoryError::AddressOutOfBounds {
                pid,
                virtual_addr_kb,
                limit_kb: alloc.requested_kb,
            });
        }
        let vpage = virtual_addr_kb / self.page_size_kb;
        let offset = virtual_addr_kb % self.page_size_kb;
        let frame = alloc
            .page_table
            .get(&vpage)
            .copied()
            .ok_or(MemoryError::AddressOutOfBounds {
                pid,
                virtual_addr_kb,
                limit_kb: alloc.requested_kb,
            })?;
        let physical_addr = frame * self.page_size_kb + offset;
        Ok((frame, offset, physical_addr))
    }

    pub fn frames(&self) -> &[Option<u32>] {
        &self.frames
    }

    pub fn allocations(&self) -> Vec<PageAllocation> {
        let mut out: Vec<_> = self.allocations.values().cloned().collect();
        out.sort_by_key(|a| a.pid);
        out
    }

    pub fn stats(&self) -> MemoryStats {
        let total_frames = self.frames.len();
        let used_frames = self.frames.iter().filter(|f| f.is_some()).count();
        let free_frames = total_frames - used_frames;
        let used_kb = used_frames * self.page_size_kb;
        let free_kb = free_frames * self.page_size_kb;
        let internal_frag: usize = self
            .allocations
            .values()
            .map(|a| a.internal_fragmentation_kb)
            .sum();
        let utilization_pct = if self.total_ram_kb > 0 {
            (used_kb as f64 / self.total_ram_kb as f64) * 100.0
        } else {
            0.0
        };

        MemoryStats {
            total_ram_kb: self.total_ram_kb,
            page_size_kb: self.page_size_kb,
            total_frames,
            used_frames,
            free_frames,
            used_kb,
            free_kb,
            internal_fragmentation_kb: internal_frag,
            utilization_pct,
        }
    }
}

// ============================================================================
// Contiguous Allocation Strategy Comparison (First-Fit, Best-Fit, Worst-Fit)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AllocationStrategy {
    FirstFit,
    BestFit,
    WorstFit,
}

impl fmt::Display for AllocationStrategy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AllocationStrategy::FirstFit => write!(f, "First-Fit"),
            AllocationStrategy::BestFit => write!(f, "Best-Fit"),
            AllocationStrategy::WorstFit => write!(f, "Worst-Fit"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySegment {
    pub start_kb: usize,
    pub size_kb: usize,
    pub owner_pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyBenchmark {
    pub strategy: String,
    pub succeeded: usize,
    pub failed: usize,
    pub used_kb: usize,
    pub free_kb: usize,
    pub free_holes: usize,
    pub largest_free_hole_kb: usize,
    pub external_fragmentation_kb: usize,
    pub segments: Vec<MemorySegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MemoryOp {
    Allocate { pid: u32, size_kb: usize },
    Deallocate { pid: u32 },
}

pub struct ContiguousAllocator {
    strategy: AllocationStrategy,
    segments: Vec<MemorySegment>,
}

impl ContiguousAllocator {
    pub fn new(total_ram_kb: usize, strategy: AllocationStrategy) -> Self {
        Self {
            strategy,
            segments: vec![MemorySegment {
                start_kb: 0,
                size_kb: total_ram_kb,
                owner_pid: None,
            }],
        }
    }

    pub fn allocate(&mut self, pid: u32, size_kb: usize) -> bool {
        if size_kb == 0 {
            return false;
        }
        let candidates: Vec<(usize, usize)> = self
            .segments
            .iter()
            .enumerate()
            .filter_map(|(idx, seg)| {
                if seg.owner_pid.is_none() && seg.size_kb >= size_kb {
                    Some((idx, seg.size_kb))
                } else {
                    None
                }
            })
            .collect();

        let chosen = match self.strategy {
            AllocationStrategy::FirstFit => candidates.first().map(|c| c.0),
            AllocationStrategy::BestFit => {
                candidates.iter().min_by_key(|&&(_, sz)| sz).map(|c| c.0)
            }
            AllocationStrategy::WorstFit => {
                candidates.iter().max_by_key(|&&(_, sz)| sz).map(|c| c.0)
            }
        };

        let Some(idx) = chosen else {
            return false;
        };

        let start = self.segments[idx].start_kb;
        let orig_size = self.segments[idx].size_kb;
        self.segments[idx] = MemorySegment {
            start_kb: start,
            size_kb,
            owner_pid: Some(pid),
        };
        if orig_size > size_kb {
            self.segments.insert(
                idx + 1,
                MemorySegment {
                    start_kb: start + size_kb,
                    size_kb: orig_size - size_kb,
                    owner_pid: None,
                },
            );
        }
        true
    }

    pub fn deallocate(&mut self, pid: u32) -> bool {
        let mut found = false;
        for seg in &mut self.segments {
            if seg.owner_pid == Some(pid) {
                seg.owner_pid = None;
                found = true;
            }
        }
        if !found {
            return false;
        }

        // Coalesce adjacent free holes
        let mut merged: Vec<MemorySegment> = Vec::with_capacity(self.segments.len());
        for seg in self.segments.drain(..) {
            if let Some(last) = merged.last_mut() {
                if last.owner_pid.is_none() && seg.owner_pid.is_none() {
                    last.size_kb += seg.size_kb;
                    continue;
                }
            }
            merged.push(seg);
        }
        self.segments = merged;
        true
    }

    pub fn benchmark_result(&self, succeeded: usize, failed: usize) -> StrategyBenchmark {
        let used_kb: usize = self
            .segments
            .iter()
            .filter(|s| s.owner_pid.is_some())
            .map(|s| s.size_kb)
            .sum();
        let free_holes: Vec<usize> = self
            .segments
            .iter()
            .filter(|s| s.owner_pid.is_none())
            .map(|s| s.size_kb)
            .collect();
        let free_kb: usize = free_holes.iter().sum();
        let largest_hole = free_holes.iter().copied().max().unwrap_or(0);
        let external_fragmentation_kb = free_kb.saturating_sub(largest_hole);

        StrategyBenchmark {
            strategy: self.strategy.to_string(),
            succeeded,
            failed,
            used_kb,
            free_kb,
            free_holes: free_holes.len(),
            largest_free_hole_kb: largest_hole,
            external_fragmentation_kb,
            segments: self.segments.clone(),
        }
    }
}

/// Runs an identical allocation/free trace across First-Fit, Best-Fit, and Worst-Fit
/// to contrast fragmentation behavior.
pub fn compare_allocation_strategies(total_ram_kb: usize, ops: &[MemoryOp]) -> Vec<StrategyBenchmark> {
    [
        AllocationStrategy::FirstFit,
        AllocationStrategy::BestFit,
        AllocationStrategy::WorstFit,
    ]
    .into_iter()
    .map(|strategy| {
        let mut alloc = ContiguousAllocator::new(total_ram_kb, strategy);
        let mut ok = 0usize;
        let mut fail = 0usize;
        for op in ops {
            match *op {
                MemoryOp::Allocate { pid, size_kb } => {
                    if alloc.allocate(pid, size_kb) {
                        ok += 1;
                    } else {
                        fail += 1;
                    }
                }
                MemoryOp::Deallocate { pid } => {
                    alloc.deallocate(pid);
                }
            }
        }
        alloc.benchmark_result(ok, fail)
    })
    .collect()
}

pub fn default_memory_ops() -> Vec<MemoryOp> {
    vec![
        MemoryOp::Allocate { pid: 1, size_kb: 200 },
        MemoryOp::Allocate { pid: 2, size_kb: 150 },
        MemoryOp::Allocate { pid: 3, size_kb: 300 },
        MemoryOp::Allocate { pid: 4, size_kb: 180 },
        MemoryOp::Deallocate { pid: 2 },
        MemoryOp::Deallocate { pid: 4 },
        MemoryOp::Allocate { pid: 5, size_kb: 120 },
        MemoryOp::Allocate { pid: 6, size_kb: 170 },
        MemoryOp::Allocate { pid: 7, size_kb: 220 },
    ]
}
