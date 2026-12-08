use crate::concurrency::{
    check_bankers_safety, run_multithreaded_simulation, simulate_deadlock_scenario,
    DeadlockDemoReport, MultithreadSyncReport,
};
use crate::memory::{
    compare_allocation_strategies, default_memory_ops, PagingMemoryManager, StrategyBenchmark,
};
use crate::process::{ProcessManager, ProcessSpec, ProcessState};
use crate::scheduler::{default_demo_workload, run_scheduler, SchedulingAlgorithm, SchedulingResult};
use std::io::{self, BufRead, Write};

pub fn render_gantt_chart(res: &SchedulingResult) -> String {
    let mut out = String::new();
    out.push_str(&format!("\n=== {} ===\n", res.algorithm));

    // Top bar
    let mut bar_top = String::new();
    let mut bar_mid = String::new();
    let mut bar_time = String::from("0");

    for slice in &res.slices {
        let dur = (slice.end_time - slice.start_time) as usize;
        let width = (dur * 3).max(slice.label.len() + 2);
        bar_top.push('+');
        bar_top.push_str(&"-".repeat(width));

        let pad_total = width.saturating_sub(slice.label.len());
        let left = pad_total / 2;
        let right = pad_total - left;
        bar_mid.push('|');
        bar_mid.push_str(&" ".repeat(left));
        bar_mid.push_str(&slice.label);
        bar_mid.push_str(&" ".repeat(right));

        let end_str = slice.end_time.to_string();
        let gap = (width + 1).saturating_sub(end_str.len());
        bar_time.push_str(&" ".repeat(gap));
        bar_time.push_str(&end_str);
    }
    bar_top.push('+');
    bar_mid.push('|');

    out.push_str(&bar_top);
    out.push('\n');
    out.push_str(&bar_mid);
    out.push('\n');
    out.push_str(&bar_top);
    out.push('\n');
    out.push_str(&bar_time);
    out.push_str("\n\n");

    // Metrics table
    out.push_str("+-----+---------+---------+-------+-------+------------+-----+-----+-----+\n");
    out.push_str("| PID | Process | Arrival | Burst | Start | Completion | TAT |  WT |  RT |\n");
    out.push_str("+-----+---------+---------+-------+-------+------------+-----+-----+-----+\n");
    for m in &res.metrics {
        out.push_str(&format!(
            "| {:>3} | {:<7} | {:>7} | {:>5} | {:>5} | {:>10} | {:>3} | {:>3} | {:>3} |\n",
            m.pid,
            m.name,
            m.arrival_time,
            m.burst_time,
            m.start_time,
            m.completion_time,
            m.turnaround_time,
            m.waiting_time,
            m.response_time
        ));
    }
    out.push_str("+-----+---------+---------+-------+-------+------------+-----+-----+-----+\n");
    out.push_str(&format!(
        "Avg Waiting Time    : {:.2}\nAvg Turnaround Time : {:.2}\nAvg Response Time   : {:.2}\nCPU Utilization     : {:.2}%\nContext Switches    : {}\nTotal Makespan      : {}\n",
        res.avg_waiting_time,
        res.avg_turnaround_time,
        res.avg_response_time,
        res.cpu_utilization_pct,
        res.context_switches,
        res.total_time
    ));

    out
}

pub fn render_state_logs(res: &SchedulingResult, limit: usize) -> String {
    let mut out = String::from("\n--- Process Lifecycle Transition Logs ---\n");
    for log in res.state_logs.iter().take(limit) {
        out.push_str(&format!(
            "  [t={:>2}] PID {:>2} ({:<4}) {:<10} -> {:<10} | {}\n",
            log.tick,
            log.pid,
            log.process_name,
            log.from.to_string(),
            log.to.to_string(),
            log.reason
        ));
    }
    if res.state_logs.len() > limit {
        out.push_str(&format!(
            "  ... ({} total transitions recorded)\n",
            res.state_logs.len()
        ));
    }
    out
}

pub fn render_paging_status(mem: &PagingMemoryManager) -> String {
    let stats = mem.stats();
    let mut out = format!(
        "\n=== Paged Physical Memory ({} KB RAM, {} KB Pages, {} Frames) ===\n",
        stats.total_ram_kb, stats.page_size_kb, stats.total_frames
    );
    out.push_str("Frame Map: ");
    for (idx, owner) in mem.frames().iter().enumerate() {
        match owner {
            Some(pid) => out.push_str(&format!("[F{idx}:P{pid}] ")),
            None => out.push_str(&format!("[F{idx}:free] ")),
        }
    }
    out.push('\n');
    out.push_str(&format!(
        "Used: {} / {} KB ({:.1}%) | Free Frames: {} | Internal Fragmentation: {} KB\n",
        stats.used_kb,
        stats.total_ram_kb,
        stats.utilization_pct,
        stats.free_frames,
        stats.internal_fragmentation_kb
    ));
    for alloc in mem.allocations() {
        let mut pages: Vec<(&usize, &usize)> = alloc.page_table.iter().collect();
        pages.sort_by_key(|&(vp, _)| *vp);
        let map_str: Vec<String> = pages.into_iter().map(|(vp, f)| format!("P{vp}->F{f}")).collect();
        out.push_str(&format!(
            "  PID {} ({}): req {} KB -> alloc {} KB (frag {} KB) | PageTable: [{}]\n",
            alloc.pid,
            alloc.process_name,
            alloc.requested_kb,
            alloc.allocated_kb,
            alloc.internal_fragmentation_kb,
            map_str.join(", ")
        ));
    }
    out
}

pub fn render_memory_comparison(benchmarks: &[StrategyBenchmark]) -> String {
    let mut out = String::from("\n=== Contiguous Memory Allocation Strategy Comparison ===\n");
    out.push_str("+-----------+---------+--------+---------+---------+-------+--------------+----------+\n");
    out.push_str("| Strategy  | Success | Failed | Used KB | Free KB | Holes | Largest Hole | Ext Frag |\n");
    out.push_str("+-----------+---------+--------+---------+---------+-------+--------------+----------+\n");
    for b in benchmarks {
        out.push_str(&format!(
            "| {:<9} | {:>7} | {:>6} | {:>7} | {:>7} | {:>5} | {:>12} | {:>8} |\n",
            b.strategy,
            b.succeeded,
            b.failed,
            b.used_kb,
            b.free_kb,
            b.free_holes,
            b.largest_free_hole_kb,
            b.external_fragmentation_kb
        ));
    }
    out.push_str("+-----------+---------+--------+---------+---------+-------+--------------+----------+\n");
    out
}

pub fn render_deadlock_report(rep: &DeadlockDemoReport) -> String {
    let mut out = String::from("\n=== Deadlock Detection & Prevention Demonstration ===\n");
    for e in &rep.scenario_edges {
        out.push_str(&format!(
            "  {} holds [{}] and requests [{}]\n",
            e.process, e.holds, e.waits_for
        ));
    }
    match &rep.cycle_detected {
        Some(cycle) => out.push_str(&format!("  Wait-For Cycle Detected  : {}\n", cycle.join(" -> "))),
        None => out.push_str("  Wait-For Cycle Detected  : None\n"),
    }
    out.push_str(&format!(
        "  Live Mutex try_lock Probe: {}\n",
        if rep.live_try_lock_blocked { "DEADLOCK REPRODUCED (blocked both threads)" } else { "NO BLOCK" }
    ));
    out.push_str(&format!(
        "  Ordered Locking Fix      : {}\n",
        if rep.ordered_prevention_succeeded { "COMPLETED CLEANLY (A -> B order)" } else { "FAILED" }
    ));
    out
}

pub fn render_sync_report(rep: &MultithreadSyncReport) -> String {
    let mut out = String::from("\n=== Multithreaded Synchronization (Arc<Mutex + Condvar> + mpsc) ===\n");
    out.push_str(&format!(
        "  Worker Threads      : {}\n  Shared Pool Units   : {} (Final available: {})\n  Total Acquisitions  : {}\n  Resource Invariant  : {}\n",
        rep.worker_count,
        rep.total_resource_units,
        rep.final_available_units,
        rep.total_acquisitions,
        if rep.invariant_preserved { "PRESERVED (zero leaks/races)" } else { "VIOLATED" }
    ));
    for ev in rep.events.iter().take(8) {
        out.push_str(&format!(
            "    [Worker {} | step {}] {} (pool avail: {})\n",
            ev.worker_id, ev.step, ev.action, ev.units_available_after
        ));
    }
    out
}

pub fn run_full_demo() -> String {
    let mut out = String::new();
    out.push_str("==================================================================\n");
    out.push_str("  ProcessX — Understand the Engine Behind Every Computer\n");
    out.push_str("==================================================================\n");

    let workload = default_demo_workload();
    let fcfs = run_scheduler(&workload, SchedulingAlgorithm::Fcfs).unwrap();
    let sjf = run_scheduler(&workload, SchedulingAlgorithm::Sjf).unwrap();
    let rr = run_scheduler(&workload, SchedulingAlgorithm::RoundRobin { quantum: 2 }).unwrap();

    out.push_str(&render_gantt_chart(&fcfs));
    out.push_str(&render_gantt_chart(&sjf));
    out.push_str(&render_gantt_chart(&rr));
    out.push_str(&render_state_logs(&rr, 15));

    // Paging & Contiguous Comparison
    let mut paging = PagingMemoryManager::new(1024, 64).unwrap();
    for (idx, p) in workload.iter().enumerate() {
        let _ = paging.allocate((idx + 1) as u32, &p.name, p.memory_kb);
    }
    out.push_str(&render_paging_status(&paging));
    if let Ok((frame, offset, phys)) = paging.translate_address(2, 100) {
        out.push_str(&format!(
            "Address Translation Test: PID 2 virtual 100 KB -> Frame {frame}, Offset {offset} KB -> Physical {phys} KB\n"
        ));
    }
    let benches = compare_allocation_strategies(1024, &default_memory_ops());
    out.push_str(&render_memory_comparison(&benches));

    // Deadlock, Banker's & Multithreading
    let dl = simulate_deadlock_scenario();
    out.push_str(&render_deadlock_report(&dl));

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
    out.push_str(&format!(
        "\nBanker's Safety Check: safe={} sequence=[{}]\n",
        bankers.is_safe,
        bankers.safe_sequence.join(" -> ")
    ));

    let sync_rep = run_multithreaded_simulation(4, 3, 3);
    out.push_str(&render_sync_report(&sync_rep));
    out
}

pub fn run_interactive() -> io::Result<()> {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut stdout = io::stdout();

    let mut pm = ProcessManager::new();
    let mut mem = PagingMemoryManager::new(1024, 64).unwrap();
    let mut tick = 0u64;

    // Seed initial demo processes into ProcessManager + Memory
    for spec in default_demo_workload() {
        let mem_kb = spec.memory_kb;
        let name = spec.name.clone();
        if let Ok(pid) = pm.create_process(spec, tick) {
            let _ = pm.admit(pid, tick);
            let _ = mem.allocate(pid, name, mem_kb);
        }
    }

    writeln!(stdout, "\n=== ProcessX Interactive OS Kernel Simulator ===")?;
    writeln!(stdout, "Tagline: Understand the Engine Behind Every Computer.\n")?;

    loop {
        writeln!(stdout, "\n--- ProcessX Menu (Tick: {tick}) ---")?;
        writeln!(stdout, "  1. List processes & states")?;
        writeln!(stdout, "  2. Create new process (+ allocate memory)")?;
        writeln!(stdout, "  3. Transition process state (Dispatch / Wait IO / Wake / Preempt / Terminate)")?;
        writeln!(stdout, "  4. Run CPU Scheduler (FCFS / SJF / Round Robin) on current processes")?;
        writeln!(stdout, "  5. Inspect Paging Frame Map & Translate Virtual Address")?;
        writeln!(stdout, "  6. Compare Memory Strategies (First-Fit vs Best-Fit vs Worst-Fit)")?;
        writeln!(stdout, "  7. Run Deadlock & Multithreading Synchronization Demos")?;
        writeln!(stdout, "  8. Run Complete Specification Demo")?;
        writeln!(stdout, "  0. Exit")?;
        write!(stdout, "Select option: ")?;
        stdout.flush()?;

        let mut choice = String::new();
        if reader.read_line(&mut choice)? == 0 {
            break;
        }
        match choice.trim() {
            "0" => {
                writeln!(stdout, "Exiting ProcessX.")?;
                break;
            }
            "1" => {
                writeln!(stdout, "\nPID | Name       | State      | Arrival | Burst | Mem KB")?;
                writeln!(stdout, "----+------------+------------+---------+-------+-------")?;
                for p in pm.list_sorted() {
                    writeln!(
                        stdout,
                        "{:>3} | {:<10} | {:<10} | {:>7} | {:>5} | {:>6}",
                        p.pid, p.name, p.state, p.arrival_time, p.burst_time, p.memory_kb
                    )?;
                }
            }
            "2" => {
                let name = prompt(&mut reader, &mut stdout, "Process name (e.g. P4): ")?;
                let arrival: u64 = prompt(&mut reader, &mut stdout, "Arrival time [0]: ")?
                    .parse()
                    .unwrap_or(0);
                let burst: u64 = prompt(&mut reader, &mut stdout, "CPU burst time [4]: ")?
                    .parse()
                    .unwrap_or(4);
                let mem_kb: usize = prompt(&mut reader, &mut stdout, "Memory required KB [128]: ")?
                    .parse()
                    .unwrap_or(128);
                match pm.create_process(ProcessSpec::new(name.clone(), arrival, burst, 1, mem_kb), tick) {
                    Ok(pid) => {
                        match mem.allocate(pid, name, mem_kb) {
                            Ok(_) => {
                                let _ = pm.admit(pid, tick);
                                writeln!(stdout, "Created PID {pid}, allocated {mem_kb} KB, state -> READY.")?;
                            }
                            Err(e) => {
                                let _ = pm.terminate(pid, tick, "Memory allocation failed");
                                writeln!(stdout, "Memory error: {e} (PID {pid} terminated).")?;
                            }
                        }
                    }
                    Err(e) => writeln!(stdout, "Error: {e}")?,
                }
            }
            "3" => {
                let pid: u32 = prompt(&mut reader, &mut stdout, "PID: ")?.parse().unwrap_or(0);
                let action = prompt(
                    &mut reader,
                    &mut stdout,
                    "Action (dispatch/wait/wake/preempt/terminate): ",
                )?;
                tick += 1;
                let res = match action.trim() {
                    "dispatch" => pm.dispatch(pid, tick),
                    "wait" => pm.block_io(pid, tick, "Disk"),
                    "wake" => pm.wake_io(pid, tick, "Disk"),
                    "preempt" => pm.preempt(pid, tick),
                    "terminate" => {
                        let r = pm.terminate(pid, tick, "Terminated by user");
                        if r.is_ok() {
                            let _ = mem.deallocate(pid);
                        }
                        r
                    }
                    other => {
                        writeln!(stdout, "Unknown action: {other}")?;
                        continue;
                    }
                };
                match res {
                    Ok(_) => writeln!(stdout, "PID {pid} transitioned cleanly at tick {tick}.")?,
                    Err(e) => writeln!(stdout, "Transition rejected: {e}")?,
                }
            }
            "4" => {
                let specs: Vec<ProcessSpec> = pm
                    .list_sorted()
                    .into_iter()
                    .filter(|p| p.state != ProcessState::Terminated)
                    .map(|p| ProcessSpec::new(p.name, p.arrival_time, p.burst_time, p.priority, p.memory_kb))
                    .collect();
                let algo = prompt(&mut reader, &mut stdout, "Algorithm (fcfs/sjf/rr) [rr]: ")?;
                let alg = match algo.trim().to_lowercase().as_str() {
                    "fcfs" => SchedulingAlgorithm::Fcfs,
                    "sjf" => SchedulingAlgorithm::Sjf,
                    _ => {
                        let q: u64 = prompt(&mut reader, &mut stdout, "Time quantum [2]: ")?
                            .parse()
                            .unwrap_or(2);
                        SchedulingAlgorithm::RoundRobin { quantum: q }
                    }
                };
                match run_scheduler(&specs, alg) {
                    Ok(res) => write!(stdout, "{}", render_gantt_chart(&res))?,
                    Err(e) => writeln!(stdout, "Scheduler error: {e}")?,
                }
            }
            "5" => {
                write!(stdout, "{}", render_paging_status(&mem))?;
                let pid_str = prompt(&mut reader, &mut stdout, "Translate virtual addr for PID (blank to skip): ")?;
                if !pid_str.trim().is_empty() {
                    if let Ok(pid) = pid_str.trim().parse::<u32>() {
                        let vaddr: usize = prompt(&mut reader, &mut stdout, "Virtual address (KB): ")?
                            .parse()
                            .unwrap_or(0);
                        match mem.translate_address(pid, vaddr) {
                            Ok((f, off, phys)) => writeln!(stdout, "Physical Frame {f}, Offset {off} KB => Physical Addr {phys} KB")?,
                            Err(e) => writeln!(stdout, "Translation error: {e}")?,
                        }
                    }
                }
            }
            "6" => {
                let benches = compare_allocation_strategies(1024, &default_memory_ops());
                write!(stdout, "{}", render_memory_comparison(&benches))?;
            }
            "7" => {
                write!(stdout, "{}", render_deadlock_report(&simulate_deadlock_scenario()))?;
                write!(stdout, "{}", render_sync_report(&run_multithreaded_simulation(4, 3, 3)))?;
            }
            "8" => {
                write!(stdout, "{}", run_full_demo())?;
            }
            _ => writeln!(stdout, "Invalid option.")?,
        }
    }
    Ok(())
}

fn prompt(
    reader: &mut dyn BufRead,
    stdout: &mut io::Stdout,
    label: &str,
) -> io::Result<String> {
    write!(stdout, "{label}")?;
    stdout.flush()?;
    let mut line = String::new();
    reader.read_line(&mut line)?;
    Ok(line.trim().to_string())
}
