use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fmt;

/// Simplified five-state process lifecycle modeled by ProcessX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProcessState {
    New,
    Ready,
    Running,
    Waiting,
    Terminated,
}

impl fmt::Display for ProcessState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            ProcessState::New => "NEW",
            ProcessState::Ready => "READY",
            ProcessState::Running => "RUNNING",
            ProcessState::Waiting => "WAITING",
            ProcessState::Terminated => "TERMINATED",
        };
        write!(f, "{label}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateTransition {
    pub tick: u64,
    pub pid: u32,
    pub process_name: String,
    pub from: ProcessState,
    pub to: ProcessState,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessSpec {
    pub name: String,
    pub arrival_time: u64,
    pub burst_time: u64,
    pub priority: u8,
    pub memory_kb: usize,
}

impl ProcessSpec {
    pub fn new(
        name: impl Into<String>,
        arrival_time: u64,
        burst_time: u64,
        priority: u8,
        memory_kb: usize,
    ) -> Self {
        Self {
            name: name.into(),
            arrival_time,
            burst_time,
            priority,
            memory_kb,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessControlBlock {
    pub pid: u32,
    pub name: String,
    pub state: ProcessState,
    pub arrival_time: u64,
    pub burst_time: u64,
    pub remaining_time: u64,
    pub priority: u8,
    pub memory_kb: usize,
    pub waiting_time: u64,
    pub turnaround_time: u64,
    pub response_time: Option<u64>,
    pub completion_time: Option<u64>,
    pub created_at_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessError {
    NotFound(u32),
    InvalidSpec(String),
    InvalidTransition {
        pid: u32,
        from: ProcessState,
        to: ProcessState,
    },
}

impl fmt::Display for ProcessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProcessError::NotFound(pid) => write!(f, "Process PID {pid} not found"),
            ProcessError::InvalidSpec(msg) => write!(f, "Invalid process specification: {msg}"),
            ProcessError::InvalidTransition { pid, from, to } => {
                write!(f, "Invalid state transition for PID {pid}: {from} -> {to}")
            }
        }
    }
}

impl std::error::Error for ProcessError {}

/// Checks whether a lifecycle transition follows the OS process state diagram.
pub fn is_valid_transition(from: ProcessState, to: ProcessState) -> bool {
    matches!(
        (from, to),
        (ProcessState::New, ProcessState::Ready)
            | (ProcessState::Ready, ProcessState::Running)
            | (ProcessState::Running, ProcessState::Ready)
            | (ProcessState::Running, ProcessState::Waiting)
            | (ProcessState::Waiting, ProcessState::Ready)
            | (ProcessState::Running, ProcessState::Terminated)
            | (ProcessState::New, ProcessState::Terminated)
            | (ProcessState::Ready, ProcessState::Terminated)
            | (ProcessState::Waiting, ProcessState::Terminated)
    )
}

/// Manages simulated Process Control Blocks, ready queue, and lifecycle audit logs.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ProcessManager {
    next_pid: u32,
    processes: HashMap<u32, ProcessControlBlock>,
    ready_queue: VecDeque<u32>,
    logs: Vec<StateTransition>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self {
            next_pid: 1,
            processes: HashMap::new(),
            ready_queue: VecDeque::new(),
            logs: Vec::new(),
        }
    }

    pub fn create_process(
        &mut self,
        spec: ProcessSpec,
        current_tick: u64,
    ) -> Result<u32, ProcessError> {
        if spec.name.trim().is_empty() {
            return Err(ProcessError::InvalidSpec(
                "Process name must not be empty".to_string(),
            ));
        }
        if spec.burst_time == 0 {
            return Err(ProcessError::InvalidSpec(
                "CPU burst time must be greater than 0".to_string(),
            ));
        }

        let pid = self.next_pid;
        self.next_pid += 1;

        let pcb = ProcessControlBlock {
            pid,
            name: spec.name,
            state: ProcessState::New,
            arrival_time: spec.arrival_time,
            burst_time: spec.burst_time,
            remaining_time: spec.burst_time,
            priority: spec.priority,
            memory_kb: spec.memory_kb,
            waiting_time: 0,
            turnaround_time: 0,
            response_time: None,
            completion_time: None,
            created_at_tick: current_tick,
        };
        self.processes.insert(pid, pcb);
        Ok(pid)
    }

    pub fn transition(
        &mut self,
        pid: u32,
        to: ProcessState,
        tick: u64,
        reason: impl Into<String>,
    ) -> Result<(), ProcessError> {
        let pcb = self
            .processes
            .get_mut(&pid)
            .ok_or(ProcessError::NotFound(pid))?;
        let from = pcb.state;
        if !is_valid_transition(from, to) {
            return Err(ProcessError::InvalidTransition { pid, from, to });
        }

        pcb.state = to;
        let name = pcb.name.clone();

        if to == ProcessState::Ready && !self.ready_queue.contains(&pid) {
            self.ready_queue.push_back(pid);
        } else if to != ProcessState::Ready {
            self.ready_queue.retain(|&queued| queued != pid);
        }

        self.logs.push(StateTransition {
            tick,
            pid,
            process_name: name,
            from,
            to,
            reason: reason.into(),
        });
        Ok(())
    }

    pub fn admit(&mut self, pid: u32, tick: u64) -> Result<(), ProcessError> {
        self.transition(pid, ProcessState::Ready, tick, "Admitted to ready queue")
    }

    pub fn dispatch(&mut self, pid: u32, tick: u64) -> Result<(), ProcessError> {
        self.transition(pid, ProcessState::Running, tick, "Dispatched to CPU")
    }

    pub fn preempt(&mut self, pid: u32, tick: u64) -> Result<(), ProcessError> {
        self.transition(
            pid,
            ProcessState::Ready,
            tick,
            "Time quantum expired / preempted",
        )
    }

    pub fn block_io(&mut self, pid: u32, tick: u64, io_device: &str) -> Result<(), ProcessError> {
        self.transition(
            pid,
            ProcessState::Waiting,
            tick,
            format!("Blocked waiting on {io_device}"),
        )
    }

    pub fn wake_io(&mut self, pid: u32, tick: u64, io_device: &str) -> Result<(), ProcessError> {
        self.transition(
            pid,
            ProcessState::Ready,
            tick,
            format!("{io_device} I/O completed"),
        )
    }

    pub fn terminate(&mut self, pid: u32, tick: u64, reason: &str) -> Result<(), ProcessError> {
        self.transition(pid, ProcessState::Terminated, tick, reason)?;
        if let Some(pcb) = self.processes.get_mut(&pid) {
            pcb.completion_time = Some(tick);
        }
        Ok(())
    }

    pub fn get(&self, pid: u32) -> Option<&ProcessControlBlock> {
        self.processes.get(&pid)
    }

    pub fn list_sorted(&self) -> Vec<ProcessControlBlock> {
        let mut out: Vec<_> = self.processes.values().cloned().collect();
        out.sort_by_key(|p| p.pid);
        out
    }

    pub fn ready_queue(&self) -> &VecDeque<u32> {
        &self.ready_queue
    }

    pub fn logs(&self) -> &[StateTransition] {
        &self.logs
    }
}
