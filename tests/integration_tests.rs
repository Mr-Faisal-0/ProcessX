use processx::concurrency::{
    check_bankers_safety, detect_wait_for_cycle, run_multithreaded_simulation,
    simulate_deadlock_scenario, ResourceEdge,
};
use processx::memory::{
    compare_allocation_strategies, default_memory_ops, AllocationStrategy, ContiguousAllocator,
    MemoryError, PagingMemoryManager,
};
use processx::process::{ProcessError, ProcessManager, ProcessSpec, ProcessState};
use processx::scheduler::{default_demo_workload, run_scheduler, SchedulingAlgorithm};

#[test]
fn process_lifecycle_valid_and_invalid_transitions() {
    let mut pm = ProcessManager::new();
    let pid = pm
        .create_process(ProcessSpec::new("Worker", 0, 4, 1, 64), 0)
        .unwrap();
    assert_eq!(pm.get(pid).unwrap().state, ProcessState::New);

    // Invalid jump New -> Running directly
    assert!(matches!(
        pm.dispatch(pid, 0),
        Err(ProcessError::InvalidTransition { .. })
    ));

    pm.admit(pid, 0).unwrap();
    pm.dispatch(pid, 1).unwrap();
    pm.block_io(pid, 2, "Disk").unwrap();
    assert_eq!(pm.get(pid).unwrap().state, ProcessState::Waiting);
    pm.wake_io(pid, 4, "Disk").unwrap();
    pm.dispatch(pid, 5).unwrap();
    pm.preempt(pid, 6).unwrap();
    pm.dispatch(pid, 7).unwrap();
    pm.terminate(pid, 9, "Done").unwrap();
    assert_eq!(pm.get(pid).unwrap().state, ProcessState::Terminated);
    assert_eq!(pm.logs().len(), 8);
}

#[test]
fn fcfs_scheduler_exact_example_metrics() {
    let workload = default_demo_workload();
    let res = run_scheduler(&workload, SchedulingAlgorithm::Fcfs).unwrap();

    assert_eq!(res.slices.len(), 3);
    assert_eq!(res.slices[0].label, "P1");
    assert_eq!((res.slices[0].start_time, res.slices[0].end_time), (0, 5));
    assert_eq!(res.slices[1].label, "P2");
    assert_eq!((res.slices[1].start_time, res.slices[1].end_time), (5, 8));
    assert_eq!(res.slices[2].label, "P3");
    assert_eq!((res.slices[2].start_time, res.slices[2].end_time), (8, 12));

    assert_eq!(res.metrics[0].waiting_time, 0);
    assert_eq!(res.metrics[0].turnaround_time, 5);
    assert_eq!(res.metrics[1].waiting_time, 4);
    assert_eq!(res.metrics[1].turnaround_time, 7);
    assert_eq!(res.metrics[2].waiting_time, 6);
    assert_eq!(res.metrics[2].turnaround_time, 10);
    assert!((res.avg_waiting_time - (10.0 / 3.0)).abs() < 1e-6);
    assert!((res.avg_turnaround_time - (22.0 / 3.0)).abs() < 1e-6);
    assert!((res.cpu_utilization_pct - 100.0).abs() < 1e-6);
    assert_eq!(res.context_switches, 2);
}

#[test]
fn round_robin_quantum_2_exact_example_metrics() {
    let workload = default_demo_workload();
    let res = run_scheduler(&workload, SchedulingAlgorithm::RoundRobin { quantum: 2 }).unwrap();

    // P1(0..2), P2(2..4), P3(4..6), P1(6..8), P2(8..9), P3(9..11), P1(11..12)
    let seq: Vec<(&str, u64, u64)> = res
        .slices
        .iter()
        .map(|s| (s.label.as_str(), s.start_time, s.end_time))
        .collect();
    assert_eq!(
        seq,
        vec![
            ("P1", 0, 2),
            ("P2", 2, 4),
            ("P3", 4, 6),
            ("P1", 6, 8),
            ("P2", 8, 9),
            ("P3", 9, 11),
            ("P1", 11, 12),
        ]
    );
    assert_eq!(res.context_switches, 6);
    assert_eq!(res.metrics[0].completion_time, 12);
    assert_eq!(res.metrics[0].waiting_time, 7);
    assert_eq!(res.metrics[1].completion_time, 9);
    assert_eq!(res.metrics[1].waiting_time, 5);
    assert_eq!(res.metrics[2].completion_time, 11);
    assert_eq!(res.metrics[2].waiting_time, 5);
}

#[test]
fn sjf_selects_shortest_ready_job_and_handles_idle_gaps() {
    let workload = vec![
        ProcessSpec::new("A", 0, 2, 1, 64),
        ProcessSpec::new("B", 5, 5, 1, 64),
        ProcessSpec::new("C", 5, 2, 1, 64),
    ];
    let res = run_scheduler(&workload, SchedulingAlgorithm::Sjf).unwrap();
    let seq: Vec<(&str, u64, u64)> = res
        .slices
        .iter()
        .map(|s| (s.label.as_str(), s.start_time, s.end_time))
        .collect();
    assert_eq!(
        seq,
        vec![("A", 0, 2), ("IDLE", 2, 5), ("C", 5, 7), ("B", 7, 12)]
    );
    assert!((res.cpu_utilization_pct - (9.0 / 12.0 * 100.0)).abs() < 1e-6);
}

#[test]
fn paging_allocation_translation_and_deallocation() {
    let mut mem = PagingMemoryManager::new(256, 64).unwrap();
    let alloc1 = mem.allocate(1, "P1", 100).unwrap();
    assert_eq!(alloc1.page_table.len(), 2); // 128 KB allocated for 100 KB request
    assert_eq!(alloc1.internal_fragmentation_kb, 28);

    let (frame, off, phys) = mem.translate_address(1, 70).unwrap();
    assert_eq!(frame, alloc1.page_table[&1]);
    assert_eq!(off, 6);
    assert_eq!(phys, frame * 64 + 6);

    assert!(matches!(
        mem.translate_address(1, 100),
        Err(MemoryError::AddressOutOfBounds { .. })
    ));

    // Remaining RAM is 128 KB; allocating 192 KB fails
    assert!(matches!(
        mem.allocate(2, "P2", 192),
        Err(MemoryError::OutOfMemory { .. })
    ));

    assert_eq!(mem.deallocate(1).unwrap(), 128);
    assert_eq!(mem.stats().free_frames, 4);
}

#[test]
fn contiguous_strategies_coalesce_and_differ_in_fragmentation() {
    let mut alloc = ContiguousAllocator::new(512, AllocationStrategy::FirstFit);
    assert!(alloc.allocate(1, 128));
    assert!(alloc.allocate(2, 128));
    assert!(alloc.deallocate(1));
    assert!(alloc.deallocate(2));
    // Adjacent holes must coalesce back into a single 512 KB segment
    let bench = alloc.benchmark_result(2, 0);
    assert_eq!(bench.free_holes, 1);
    assert_eq!(bench.largest_free_hole_kb, 512);

    let comparison = compare_allocation_strategies(1024, &default_memory_ops());
    assert_eq!(comparison.len(), 3);
}

#[test]
fn deadlock_cycle_detection_bankers_and_multithreaded_sync() {
    let edges = vec![
        ResourceEdge {
            process: "P1".into(),
            holds: "R1".into(),
            waits_for: "R2".into(),
        },
        ResourceEdge {
            process: "P2".into(),
            holds: "R2".into(),
            waits_for: "R1".into(),
        },
    ];
    let cycle = detect_wait_for_cycle(&edges);
    assert!(cycle.is_some());

    let demo = simulate_deadlock_scenario();
    assert!(demo.cycle_detected.is_some());
    assert!(demo.live_try_lock_blocked);
    assert!(demo.ordered_prevention_succeeded);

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
    assert!(bankers.is_safe);
    assert_eq!(bankers.safe_sequence.len(), 5);

    let unsafe_bankers = check_bankers_safety(
        &["P1".into(), "P2".into()],
        &[vec![1, 0], vec![0, 1]],
        &[vec![2, 2], vec![2, 2]],
        &[0, 0],
    );
    assert!(!unsafe_bankers.is_safe);

    let sync = run_multithreaded_simulation(4, 3, 5);
    assert!(sync.invariant_preserved);
    assert_eq!(sync.final_available_units, 3);
    assert_eq!(sync.total_acquisitions, 20);
}
