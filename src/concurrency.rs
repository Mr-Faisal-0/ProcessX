use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc, Barrier, Condvar, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreadEvent {
    pub worker_id: usize,
    pub step: usize,
    pub action: String,
    pub units_available_after: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultithreadSyncReport {
    pub worker_count: usize,
    pub total_resource_units: usize,
    pub final_available_units: usize,
    pub total_acquisitions: usize,
    pub invariant_preserved: bool,
    pub events: Vec<ThreadEvent>,
}

struct SharedPool {
    available: usize,
    total_acquisitions: usize,
}

/// Spawns real OS worker threads coordinated via `Arc<(Mutex<SharedPool>, Condvar)>`
/// and `mpsc` channels to demonstrate synchronized shared-resource access without data races.
pub fn run_multithreaded_simulation(
    worker_count: usize,
    total_units: usize,
    iterations_per_worker: usize,
) -> MultithreadSyncReport {
    let pool = Arc::new((
        Mutex::new(SharedPool {
            available: total_units,
            total_acquisitions: 0,
        }),
        Condvar::new(),
    ));
    let (tx, rx) = mpsc::channel::<ThreadEvent>();

    let mut handles = Vec::with_capacity(worker_count);
    for worker_id in 0..worker_count {
        let pool_ref = Arc::clone(&pool);
        let tx_ref = tx.clone();
        let demand = (worker_id % total_units.max(1)) + 1;

        handles.push(thread::spawn(move || {
            let (lock, cvar) = &*pool_ref;
            for step in 0..iterations_per_worker {
                let avail_after_acquire = {
                    let mut guard = lock.lock().unwrap();
                    while guard.available < demand {
                        guard = cvar.wait(guard).unwrap();
                    }
                    guard.available -= demand;
                    guard.total_acquisitions += 1;
                    guard.available
                };
                let _ = tx_ref.send(ThreadEvent {
                    worker_id,
                    step,
                    action: format!("ACQUIRED {demand} unit(s)"),
                    units_available_after: avail_after_acquire,
                });

                // Simulate bounded critical-section work
                thread::sleep(Duration::from_millis(2));

                let avail_after_release = {
                    let mut guard = lock.lock().unwrap();
                    guard.available += demand;
                    let after = guard.available;
                    cvar.notify_all();
                    after
                };
                let _ = tx_ref.send(ThreadEvent {
                    worker_id,
                    step,
                    action: format!("RELEASED {demand} unit(s)"),
                    units_available_after: avail_after_release,
                });
            }
        }));
    }
    drop(tx);

    for handle in handles {
        handle.join().expect("worker thread panicked");
    }

    let events: Vec<ThreadEvent> = rx.into_iter().collect();
    let final_guard = pool.0.lock().unwrap();
    let expected_acquisitions = worker_count * iterations_per_worker;
    let invariant_preserved = final_guard.available == total_units
        && final_guard.total_acquisitions == expected_acquisitions;

    MultithreadSyncReport {
        worker_count,
        total_resource_units: total_units,
        final_available_units: final_guard.available,
        total_acquisitions: final_guard.total_acquisitions,
        invariant_preserved,
        events,
    }
}

// ============================================================================
// Deadlock Detection (Wait-For Graph + Ordered Prevention) & Banker's Algorithm
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceEdge {
    pub process: String,
    pub holds: String,
    pub waits_for: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadlockDemoReport {
    pub scenario_edges: Vec<ResourceEdge>,
    pub cycle_detected: Option<Vec<String>>,
    pub live_try_lock_blocked: bool,
    pub ordered_prevention_succeeded: bool,
    pub summary: String,
}

/// Detects a circular wait cycle in a Resource Allocation Graph where each edge
/// specifies a process holding `holds` and requesting `waits_for`.
pub fn detect_wait_for_cycle(edges: &[ResourceEdge]) -> Option<Vec<String>> {
    let mut resource_holder: HashMap<&str, &str> = HashMap::new();
    for e in edges {
        resource_holder.insert(e.holds.as_str(), e.process.as_str());
    }

    let mut wait_graph: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in edges {
        if let Some(&holder) = resource_holder.get(e.waits_for.as_str()) {
            if holder != e.process.as_str() {
                wait_graph.entry(e.process.as_str()).or_default().push(holder);
            }
        }
    }

    fn dfs<'a>(
        node: &'a str,
        graph: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut Vec<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Option<Vec<String>> {
        if let Some(pos) = visiting.iter().position(|&n| n == node) {
            let mut cycle: Vec<String> = visiting[pos..].iter().map(|s| (*s).to_string()).collect();
            cycle.push(node.to_string());
            return Some(cycle);
        }
        if visited.contains(node) {
            return None;
        }
        visiting.push(node);
        if let Some(neighbors) = graph.get(node) {
            for &next in neighbors {
                if let Some(cycle) = dfs(next, graph, visiting, visited) {
                    return Some(cycle);
                }
            }
        }
        visiting.pop();
        visited.insert(node);
        None
    }

    let mut visited = HashSet::new();
    let mut keys: Vec<&str> = wait_graph.keys().copied().collect();
    keys.sort_unstable();
    for proc_name in keys {
        let mut visiting = Vec::new();
        if let Some(cycle) = dfs(proc_name, &wait_graph, &mut visiting, &mut visited) {
            return Some(cycle);
        }
    }
    None
}

/// Demonstrates both a circular-wait deadlock (detected via RAG + non-blocking `try_lock`)
/// and deadlock prevention via canonical lock ordering.
pub fn simulate_deadlock_scenario() -> DeadlockDemoReport {
    let edges = vec![
        ResourceEdge {
            process: "P1".to_string(),
            holds: "Mutex_A (Printer)".to_string(),
            waits_for: "Mutex_B (Disk)".to_string(),
        },
        ResourceEdge {
            process: "P2".to_string(),
            holds: "Mutex_B (Disk)".to_string(),
            waits_for: "Mutex_A (Printer)".to_string(),
        },
    ];
    let cycle_detected = detect_wait_for_cycle(&edges);

    // Probe real Rust Mutex circular wait deterministically using a two-phase Barrier
    // so both threads hold their initial lock simultaneously while calling try_lock().
    let res_a = Arc::new(Mutex::new("ResourceA"));
    let res_b = Arc::new(Mutex::new("ResourceB"));
    let barrier_acquired = Arc::new(Barrier::new(2));
    let barrier_probed = Arc::new(Barrier::new(2));

    let live_try_lock_blocked = {
        let a1 = Arc::clone(&res_a);
        let b1 = Arc::clone(&res_b);
        let acq1 = Arc::clone(&barrier_acquired);
        let prb1 = Arc::clone(&barrier_probed);
        let h1 = thread::spawn(move || {
            let _ga = a1.lock().unwrap();
            acq1.wait();
            let blocked = b1.try_lock().is_err();
            prb1.wait();
            blocked
        });

        let a2 = Arc::clone(&res_a);
        let b2 = Arc::clone(&res_b);
        let acq2 = Arc::clone(&barrier_acquired);
        let prb2 = Arc::clone(&barrier_probed);
        let h2 = thread::spawn(move || {
            let _gb = b2.lock().unwrap();
            acq2.wait();
            let blocked = a2.try_lock().is_err();
            prb2.wait();
            blocked
        });

        h1.join().unwrap() && h2.join().unwrap()
    };

    // Prevention: Acquire locks in consistent canonical order (res_a -> res_b)
    let ordered_prevention_succeeded = {
        let mut workers = Vec::new();
        for _ in 0..2 {
            let a = Arc::clone(&res_a);
            let b = Arc::clone(&res_b);
            workers.push(thread::spawn(move || {
                let _ga = a.lock().unwrap();
                let _gb = b.lock().unwrap();
                true
            }));
        }
        workers.into_iter().all(|w| w.join().unwrap_or(false))
    };

    DeadlockDemoReport {
        scenario_edges: edges,
        cycle_detected,
        live_try_lock_blocked,
        ordered_prevention_succeeded,
        summary: "Circular wait detected cleanly via wait-for graph & try_lock; prevented via canonical lock ordering (A -> B).".to_string(),
    }
}

/// Banker's Algorithm safety analyzer for multi-resource deadlock avoidance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankersReport {
    pub is_safe: bool,
    pub safe_sequence: Vec<String>,
    pub available: Vec<usize>,
}

pub fn check_bankers_safety(
    process_names: &[String],
    allocation: &[Vec<usize>],
    max_need: &[Vec<usize>],
    available: &[usize],
) -> BankersReport {
    let n = process_names.len();
    let m = available.len();
    let mut work = available.to_vec();
    let mut finish = vec![false; n];
    let mut safe_sequence = Vec::with_capacity(n);

    let need: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..m)
                .map(|j| max_need[i][j].saturating_sub(allocation[i][j]))
                .collect()
        })
        .collect();

    loop {
        let mut progressed = false;
        for i in 0..n {
            if !finish[i] && (0..m).all(|j| need[i][j] <= work[j]) {
                for j in 0..m {
                    work[j] += allocation[i][j];
                }
                finish[i] = true;
                safe_sequence.push(process_names[i].clone());
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }

    let is_safe = finish.iter().all(|&f| f);
    BankersReport {
        is_safe,
        safe_sequence: if is_safe { safe_sequence } else { Vec::new() },
        available: work,
    }
}
