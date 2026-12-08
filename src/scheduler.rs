use crate::process::{ProcessError, ProcessManager, ProcessSpec, ProcessState, StateTransition};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchedulingAlgorithm {
    Fcfs,
    Sjf,
    RoundRobin { quantum: u64 },
}

impl fmt::Display for SchedulingAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchedulingAlgorithm::Fcfs => write!(f, "FCFS (First-Come, First-Served)"),
            SchedulingAlgorithm::Sjf => write!(f, "SJF (Shortest Job First - Non-Preemptive)"),
            SchedulingAlgorithm::RoundRobin { quantum } => {
                write!(f, "Round Robin (Quantum = {quantum})")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GanttSlice {
    pub pid: Option<u32>,
    pub label: String,
    pub start_time: u64,
    pub end_time: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessScheduleMetrics {
    pub pid: u32,
    pub name: String,
    pub arrival_time: u64,
    pub burst_time: u64,
    pub start_time: u64,
    pub completion_time: u64,
    pub turnaround_time: u64,
    pub waiting_time: u64,
    pub response_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulingResult {
    pub algorithm: String,
    pub slices: Vec<GanttSlice>,
    pub metrics: Vec<ProcessScheduleMetrics>,
    pub state_logs: Vec<StateTransition>,
    pub avg_waiting_time: f64,
    pub avg_turnaround_time: f64,
    pub avg_response_time: f64,
    pub cpu_utilization_pct: f64,
    pub context_switches: usize,
    pub total_time: u64,
}

#[derive(Debug, Clone)]
struct SimSlot {
    pid: u32,
    name: String,
    arrival: u64,
    burst: u64,
    remaining: u64,
    start_time: Option<u64>,
    completion_time: Option<u64>,
    admitted: bool,
}

fn append_slice(slices: &mut Vec<GanttSlice>, pid: Option<u32>, label: &str, start: u64, end: u64) {
    if start >= end {
        return;
    }
    if let Some(last) = slices.last_mut() {
        if last.pid == pid && last.end_time == start {
            last.end_time = end;
            return;
        }
    }
    slices.push(GanttSlice {
        pid,
        label: label.to_string(),
        start_time: start,
        end_time: end,
    });
}

/// Runs FCFS, SJF, or Round Robin scheduling over a workload, capturing exact
/// Gantt slices, process lifecycle state transitions, waiting/turnaround metrics,
/// CPU utilization, and context switches.
pub fn run_scheduler(
    specs: &[ProcessSpec],
    algorithm: SchedulingAlgorithm,
) -> Result<SchedulingResult, ProcessError> {
    if specs.is_empty() {
        return Err(ProcessError::InvalidSpec(
            "Scheduler requires at least one process".to_string(),
        ));
    }
    if let SchedulingAlgorithm::RoundRobin { quantum } = algorithm {
        if quantum == 0 {
            return Err(ProcessError::InvalidSpec(
                "Round Robin quantum must be > 0".to_string(),
            ));
        }
    }

    let mut pm = ProcessManager::new();
    let mut slots = Vec::with_capacity(specs.len());
    for spec in specs {
        let pid = pm.create_process(spec.clone(), 0)?;
        slots.push(SimSlot {
            pid,
            name: spec.name.clone(),
            arrival: spec.arrival_time,
            burst: spec.burst_time,
            remaining: spec.burst_time,
            start_time: None,
            completion_time: None,
            admitted: false,
        });
    }

    // Order indices by arrival time then PID for deterministic arrival scanning
    let mut arrival_order: Vec<usize> = (0..slots.len()).collect();
    arrival_order.sort_by_key(|&idx| (slots[idx].arrival, slots[idx].pid));

    let mut ready_queue: VecDeque<usize> = VecDeque::new();
    let mut slices: Vec<GanttSlice> = Vec::new();
    let mut time: u64 = 0;
    let mut completed = 0usize;
    let mut prev_pid: Option<u32> = None;
    let mut context_switches = 0usize;
    let mut busy_time = 0u64;

    let admit_arrivals = |now: u64,
                          slots: &mut [SimSlot],
                          queue: &mut VecDeque<usize>,
                          pm: &mut ProcessManager|
     -> Result<(), ProcessError> {
        for &idx in &arrival_order {
            if !slots[idx].admitted && slots[idx].arrival <= now {
                slots[idx].admitted = true;
                pm.admit(slots[idx].pid, now)?;
                queue.push_back(idx);
            }
        }
        Ok(())
    };

    admit_arrivals(time, &mut slots, &mut ready_queue, &mut pm)?;

    while completed < slots.len() {
        if ready_queue.is_empty() {
            // Jump to next arrival and emit IDLE Gantt segment
            let next_arrival = arrival_order
                .iter()
                .filter(|&&idx| !slots[idx].admitted)
                .map(|&idx| slots[idx].arrival)
                .min()
                .expect("uncompleted slots must have remaining arrivals");
            if next_arrival > time {
                append_slice(&mut slices, None, "IDLE", time, next_arrival);
                time = next_arrival;
            }
            admit_arrivals(time, &mut slots, &mut ready_queue, &mut pm)?;
            continue;
        }

        let next_idx = match algorithm {
            SchedulingAlgorithm::Fcfs | SchedulingAlgorithm::RoundRobin { .. } => {
                ready_queue.pop_front().unwrap()
            }
            SchedulingAlgorithm::Sjf => {
                let mut best_pos = 0usize;
                for pos in 1..ready_queue.len() {
                    let cand = ready_queue[pos];
                    let best = ready_queue[best_pos];
                    if (slots[cand].burst, slots[cand].arrival, slots[cand].pid)
                        < (slots[best].burst, slots[best].arrival, slots[best].pid)
                    {
                        best_pos = pos;
                    }
                }
                ready_queue.remove(best_pos).unwrap()
            }
        };

        let pid = slots[next_idx].pid;
        if let Some(last) = prev_pid {
            if last != pid {
                context_switches += 1;
            }
        }
        prev_pid = Some(pid);

        if slots[next_idx].start_time.is_none() {
            slots[next_idx].start_time = Some(time);
        }
        pm.dispatch(pid, time)?;

        let run_for = match algorithm {
            SchedulingAlgorithm::RoundRobin { quantum } => slots[next_idx].remaining.min(quantum),
            SchedulingAlgorithm::Fcfs | SchedulingAlgorithm::Sjf => slots[next_idx].remaining,
        };

        let start = time;
        let end = time + run_for;
        append_slice(&mut slices, Some(pid), &slots[next_idx].name, start, end);
        slots[next_idx].remaining -= run_for;
        busy_time += run_for;
        time = end;

        // Admit arrivals that occurred during [start..end] before re-queueing preempted task
        admit_arrivals(time, &mut slots, &mut ready_queue, &mut pm)?;

        if slots[next_idx].remaining == 0 {
            slots[next_idx].completion_time = Some(time);
            pm.terminate(pid, time, "CPU burst completed")?;
            completed += 1;
        } else {
            pm.preempt(pid, time)?;
            ready_queue.push_back(next_idx);
        }
    }

    let mut metrics = Vec::with_capacity(slots.len());
    let mut sum_wt = 0u64;
    let mut sum_tat = 0u64;
    let mut sum_rt = 0u64;

    for slot in &slots {
        let start = slot.start_time.unwrap_or(0);
        let completion = slot.completion_time.unwrap_or(time);
        let tat = completion - slot.arrival;
        let wt = tat - slot.burst;
        let rt = start - slot.arrival;
        sum_wt += wt;
        sum_tat += tat;
        sum_rt += rt;

        metrics.push(ProcessScheduleMetrics {
            pid: slot.pid,
            name: slot.name.clone(),
            arrival_time: slot.arrival,
            burst_time: slot.burst,
            start_time: start,
            completion_time: completion,
            turnaround_time: tat,
            waiting_time: wt,
            response_time: rt,
        });
    }
    metrics.sort_by_key(|m| m.pid);

    let n = metrics.len() as f64;
    let total_time = time;
    let cpu_utilization_pct = if total_time > 0 {
        (busy_time as f64 / total_time as f64) * 100.0
    } else {
        0.0
    };

    // Assert every scheduled process reached Terminated state
    debug_assert!(pm
        .list_sorted()
        .iter()
        .all(|p| p.state == ProcessState::Terminated));

    Ok(SchedulingResult {
        algorithm: algorithm.to_string(),
        slices,
        metrics,
        state_logs: pm.logs().to_vec(),
        avg_waiting_time: sum_wt as f64 / n,
        avg_turnaround_time: sum_tat as f64 / n,
        avg_response_time: sum_rt as f64 / n,
        cpu_utilization_pct,
        context_switches,
        total_time,
    })
}

/// Returns the classic three-process demonstration workload from the specification:
/// P1 (arrival 0, burst 5), P2 (arrival 1, burst 3), P3 (arrival 2, burst 4).
pub fn default_demo_workload() -> Vec<ProcessSpec> {
    vec![
        ProcessSpec::new("P1", 0, 5, 2, 128),
        ProcessSpec::new("P2", 1, 3, 1, 192),
        ProcessSpec::new("P3", 2, 4, 3, 256),
    ]
}
