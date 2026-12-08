use processx::concurrency::{
    check_bankers_safety, run_multithreaded_simulation, simulate_deadlock_scenario,
};
use processx::memory::{compare_allocation_strategies, default_memory_ops, PagingMemoryManager};
use processx::process::ProcessSpec;
use processx::scheduler::{default_demo_workload, run_scheduler, SchedulingAlgorithm};
use processx::ui::{
    render_deadlock_report, render_gantt_chart, render_memory_comparison, render_paging_status,
    render_state_logs, render_sync_report, run_full_demo, run_interactive,
};
use serde::Serialize;
use std::env;
use std::fs;
use std::process;

#[derive(Serialize)]
struct FullJsonExport {
    workload: Vec<ProcessSpec>,
    fcfs: processx::scheduler::SchedulingResult,
    sjf: processx::scheduler::SchedulingResult,
    round_robin: processx::scheduler::SchedulingResult,
    paging: processx::memory::MemoryStats,
    contiguous_comparison: Vec<processx::memory::StrategyBenchmark>,
    deadlock: processx::concurrency::DeadlockDemoReport,
    bankers: processx::concurrency::BankersReport,
    multithreading: processx::concurrency::MultithreadSyncReport,
}

fn print_help() {
    println!(
        "ProcessX v1.0.0 — Understand the Engine Behind Every Computer.\n\n\
         Usage:\n  \
           processx [command [options]]\n\n\
         Commands (omit command to start interactive OS Simulator menu):\n  \
           demo                  Run complete spec showcase (FCFS, SJF, RR, Memory, Deadlock, Threads)\n  \
           schedule <alg> [q]    Run fcfs | sjf | rr (with optional quantum, default 2)\n  \
           workload <file.json>  Load JSON workload and compare FCFS, SJF, and Round Robin\n  \
           memory                Show paging frame table & First/Best/Worst-Fit comparison\n  \
           deadlock              Run circular-wait deadlock detection & ordered lock fix + Banker's check\n  \
           sync                  Run multithreaded Arc<Mutex + Condvar> resource pool simulation\n  \
           export-json <out>     Serialize full simulation report to JSON\n  \
           --help / -h           Show this help message"
    );
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(err) = run_interactive() {
            eprintln!("Interactive session error: {err}");
            process::exit(1);
        }
        return;
    }

    let cmd = args[0].as_str();
    match cmd {
        "-h" | "--help" => print_help(),
        "demo" => print!("{}", run_full_demo()),
        "schedule" => {
            let alg_str = args.get(1).map(|s| s.as_str()).unwrap_or("rr");
            let quantum: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
            let alg = match alg_str {
                "fcfs" => SchedulingAlgorithm::Fcfs,
                "sjf" => SchedulingAlgorithm::Sjf,
                "rr" => SchedulingAlgorithm::RoundRobin { quantum },
                other => {
                    eprintln!("Unknown scheduler algorithm '{other}'. Use fcfs, sjf, or rr.");
                    process::exit(1);
                }
            };
            let workload = default_demo_workload();
            match run_scheduler(&workload, alg) {
                Ok(res) => {
                    print!("{}", render_gantt_chart(&res));
                    print!("{}", render_state_logs(&res, 20));
                }
                Err(e) => {
                    eprintln!("Scheduler error: {e}");
                    process::exit(1);
                }
            }
        }
        "workload" => {
            let Some(path) = args.get(1) else {
                eprintln!("Usage: processx workload <path/to/workload.json>");
                process::exit(1);
            };
            let raw = fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("Failed to read '{path}': {e}");
                process::exit(1);
            });
            let workload: Vec<ProcessSpec> = serde_json::from_str(&raw).unwrap_or_else(|e| {
                eprintln!("Invalid workload JSON in '{path}': {e}");
                process::exit(1);
            });
            let quantum: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
            for alg in [
                SchedulingAlgorithm::Fcfs,
                SchedulingAlgorithm::Sjf,
                SchedulingAlgorithm::RoundRobin { quantum },
            ] {
                let res = run_scheduler(&workload, alg).unwrap_or_else(|e| {
                    eprintln!("Scheduler error: {e}");
                    process::exit(1);
                });
                print!("{}", render_gantt_chart(&res));
            }
        }
        "memory" => {
            let mut paging = PagingMemoryManager::new(1024, 64).unwrap();
            for (idx, p) in default_demo_workload().iter().enumerate() {
                let _ = paging.allocate((idx + 1) as u32, &p.name, p.memory_kb);
            }
            print!("{}", render_paging_status(&paging));
            let benches = compare_allocation_strategies(1024, &default_memory_ops());
            print!("{}", render_memory_comparison(&benches));
        }
        "deadlock" => {
            let dl = simulate_deadlock_scenario();
            print!("{}", render_deadlock_report(&dl));
            let bankers = check_bankers_safety(
                &[
                    "P1".into(),
                    "P2".into(),
                    "P3".into(),
                    "P4".into(),
                    "P5".into(),
                ],
                &[
                    vec![0, 1, 0],
                    vec![2, 0, 0],
                    vec![3, 0, 2],
                    vec![2, 1, 1],
                    vec![0, 0, 2],
                ],
                &[
                    vec![7, 5, 3],
                    vec![3, 2, 2],
                    vec![9, 0, 2],
                    vec![2, 2, 2],
                    vec![4, 3, 3],
                ],
                &[3, 3, 2],
            );
            println!(
                "Banker's Safety Check: safe={} sequence=[{}]",
                bankers.is_safe,
                bankers.safe_sequence.join(" -> ")
            );
        }
        "sync" => {
            let rep = run_multithreaded_simulation(4, 3, 3);
            print!("{}", render_sync_report(&rep));
        }
        "export-json" => {
            let out_path = args.get(1).map(|s| s.as_str()).unwrap_or("processx_report.json");
            let workload = default_demo_workload();
            let fcfs = run_scheduler(&workload, SchedulingAlgorithm::Fcfs).unwrap();
            let sjf = run_scheduler(&workload, SchedulingAlgorithm::Sjf).unwrap();
            let round_robin =
                run_scheduler(&workload, SchedulingAlgorithm::RoundRobin { quantum: 2 }).unwrap();
            let mut paging = PagingMemoryManager::new(1024, 64).unwrap();
            for (idx, p) in workload.iter().enumerate() {
                let _ = paging.allocate((idx + 1) as u32, &p.name, p.memory_kb);
            }
            let payload = FullJsonExport {
                workload,
                fcfs,
                sjf,
                round_robin,
                paging: paging.stats(),
                contiguous_comparison: compare_allocation_strategies(1024, &default_memory_ops()),
                deadlock: simulate_deadlock_scenario(),
                bankers: check_bankers_safety(
                    &[
                        "P1".into(),
                        "P2".into(),
                        "P3".into(),
                        "P4".into(),
                        "P5".into(),
                    ],
                    &[
                        vec![0, 1, 0],
                        vec![2, 0, 0],
                        vec![3, 0, 2],
                        vec![2, 1, 1],
                        vec![0, 0, 2],
                    ],
                    &[
                        vec![7, 5, 3],
                        vec![3, 2, 2],
                        vec![9, 0, 2],
                        vec![2, 2, 2],
                        vec![4, 3, 3],
                    ],
                    &[3, 3, 2],
                ),
                multithreading: run_multithreaded_simulation(4, 3, 3),
            };
            let json = serde_json::to_string_pretty(&payload).unwrap();
            fs::write(out_path, json).unwrap_or_else(|e| {
                eprintln!("Failed to write '{out_path}': {e}");
                process::exit(1);
            });
            println!("Exported ProcessX JSON report to {out_path}");
        }
        other => {
            eprintln!("Unknown command: {other}\n");
            print_help();
            process::exit(1);
        }
    }
}
