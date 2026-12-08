import React, { useMemo, useState } from "react";
import {
  INITIAL_WORKLOAD,
  checkBankersJS,
  compareContiguousJS,
  runSchedulerJS,
  simulatePagingJS
} from "./simEngine.js";

const COLORS = ["#14b8a6", "#60a5fa", "#f59e0b", "#f472b6", "#a78bfa", "#34d399"];
const procColor = (pid) => (pid ? COLORS[(pid - 1) % COLORS.length] : "#334155");

const VALID_TRANSITIONS = {
  NEW: [{ to: "READY", label: "Admit -> READY" }],
  READY: [{ to: "RUNNING", label: "Dispatch -> RUNNING" }, { to: "TERMINATED", label: "Kill -> TERMINATED" }],
  RUNNING: [
    { to: "WAITING", label: "I/O Block -> WAITING" },
    { to: "READY", label: "Preempt -> READY" },
    { to: "TERMINATED", label: "Exit -> TERMINATED" }
  ],
  WAITING: [{ to: "READY", label: "I/O Done -> READY" }, { to: "TERMINATED", label: "Kill -> TERMINATED" }],
  TERMINATED: []
};

export default function App() {
  const [tab, setTab] = useState("scheduler");
  const [workload, setWorkload] = useState(INITIAL_WORKLOAD);
  const [algorithm, setAlgorithm] = useState("RR");
  const [quantum, setQuantum] = useState(2);
  const [newProc, setNewProc] = useState({ name: "P4", arrival: 3, burst: 4, memoryKb: 128 });
  const [playbackTick, setPlaybackTick] = useState(null);

  // Lifecycle simulator state
  const [procState, setProcState] = useState("NEW");
  const [lifecycleLog, setLifecycleLog] = useState([
    { tick: 0, msg: "Process P1 created in state NEW" }
  ]);

  // Memory state
  const [ramKb, setRamKb] = useState(1024);
  const [pageKb, setPageKb] = useState(64);
  const [vPid, setVPid] = useState(2);
  const [vAddr, setVAddr] = useState(100);

  // Concurrency / Deadlock / Banker's state
  const [lockOrdered, setLockOrdered] = useState(false);
  const [bankersAvail, setBankersAvail] = useState([3, 3, 2]);

  const result = useMemo(
    () => runSchedulerJS(workload, algorithm, quantum),
    [workload, algorithm, quantum]
  );

  const fcfsCompare = useMemo(() => runSchedulerJS(workload, "FCFS", quantum), [workload, quantum]);
  const sjfCompare = useMemo(() => runSchedulerJS(workload, "SJF", quantum), [workload, quantum]);
  const rrCompare = useMemo(() => runSchedulerJS(workload, "RR", quantum), [workload, quantum]);

  const paging = useMemo(
    () => simulatePagingJS(workload, ramKb, pageKb),
    [workload, ramKb, pageKb]
  );
  const contiguous = useMemo(() => compareContiguousJS(1024), []);

  const bankers = useMemo(
    () =>
      checkBankersJS(
        [
          [0, 1, 0],
          [2, 0, 0],
          [3, 0, 2],
          [2, 1, 1],
          [0, 0, 2]
        ],
        [
          [7, 5, 3],
          [3, 2, 2],
          [9, 0, 2],
          [2, 2, 2],
          [4, 3, 3]
        ],
        bankersAvail
      ),
    [bankersAvail]
  );

  const activeTick = playbackTick === null ? result?.totalTime || 0 : playbackTick;

  const translationResult = useMemo(() => {
    const alloc = paging.allocations.find((a) => a.pid === Number(vPid));
    if (!alloc) return { err: `PID ${vPid} is not allocated in RAM` };
    if (vAddr < 0 || vAddr >= alloc.requestedKb) {
      return { err: `Segmentation Fault: ${vAddr} KB >= process limit ${alloc.requestedKb} KB` };
    }
    const vp = Math.floor(vAddr / paging.pageSizeKb);
    const off = vAddr % paging.pageSizeKb;
    const entry = alloc.pageTable.find((x) => x.vpage === vp);
    const phys = entry.frame * paging.pageSizeKb + off;
    return { frame: entry.frame, vpage: vp, off, phys };
  }, [paging, vPid, vAddr]);

  const addProcess = (e) => {
    e.preventDefault();
    if (!newProc.name.trim()) return;
    const nextId = Math.max(0, ...workload.map((w) => w.id)) + 1;
    setWorkload([
      ...workload,
      {
        id: nextId,
        name: newProc.name.trim(),
        arrival: Number(newProc.arrival) || 0,
        burst: Math.max(1, Number(newProc.burst) || 1),
        memoryKb: Math.max(16, Number(newProc.memoryKb) || 64)
      }
    ]);
    setNewProc({ name: `P${nextId + 1}`, arrival: 0, burst: 4, memoryKb: 128 });
    setPlaybackTick(null);
  };

  const removeProcess = (id) => {
    if (workload.length <= 1) return;
    setWorkload(workload.filter((w) => w.id !== id));
    setPlaybackTick(null);
  };

  const triggerTransition = (toState, label) => {
    const nextTick = lifecycleLog.length;
    setLifecycleLog((prev) => [
      { tick: nextTick, msg: `[t=${nextTick}] P1: ${procState} -> ${toState} (${label})` },
      ...prev
    ]);
    setProcState(toState);
  };

  return (
    <div>
      <header className="topbar">
        <div className="topbar-inner">
          <div className="brand">
            <div className="logo">PX</div>
            <div>
              <div className="brand-name">ProcessX</div>
              <div className="brand-tag">Understand the Engine Behind Every Computer.</div>
            </div>
          </div>
          <div className="row-flex">
            <button
              className="btn btn-sm"
              onClick={() => {
                setWorkload(INITIAL_WORKLOAD);
                setPlaybackTick(null);
              }}
            >
              Reset Demo Workload
            </button>
            <a
              className="btn btn-primary btn-sm"
              href="https://github.com/Mr-Faisal-0/ProcessX"
              target="_blank"
              rel="noopener noreferrer"
            >
              GitHub Repo
            </a>
          </div>
        </div>
      </header>

      <section className="hero">
        <div className="hero-inner">
          <div>
            <h1>Rust Operating System Process, Scheduling &amp; Memory Simulator</h1>
            <p>
              Visualize how an OS kernel schedules CPU bursts (FCFS, SJF, Round Robin), transitions
              PCBs across 5 states, maps virtual pages to physical RAM frames, synchronizes threads,
              and detects or prevents resource-allocation deadlocks.
            </p>
            <div className="pills">
              <span className="pill-tag">Rust + Serde JSON</span>
              <span className="pill-tag">FCFS / SJF / Round Robin</span>
              <span className="pill-tag">Paging &amp; Fit Strategies</span>
              <span className="pill-tag">Arc&lt;Mutex + Condvar&gt;</span>
              <span className="pill-tag">Wait-For Deadlock &amp; Banker&apos;s</span>
            </div>
          </div>
          <pre className="terminal-preview mono">{`$ cargo run -- demo
=== Round Robin (Quantum = 2) ===
+------+------+------+------+----+------+----+
|  P1  |  P2  |  P3  |  P1  | P2 |  P3  | P1 |
+------+------+------+------+----+------+----+
0      2      4      6      8    9     11   12
Avg WT: 5.67 | Avg TAT: 9.67 | Switches: 6`}</pre>
        </div>
      </section>

      <main className="container">
        {result && (
          <section className="kpi-grid">
            <div className="kpi-card">
              <div className="kpi-label">Active Algorithm</div>
              <div className="kpi-val">{algorithm === "RR" ? `RR (q=${quantum})` : algorithm}</div>
            </div>
            <div className="kpi-card">
              <div className="kpi-label">Avg Waiting Time</div>
              <div className="kpi-val">{result.avgWaiting.toFixed(2)}</div>
            </div>
            <div className="kpi-card">
              <div className="kpi-label">Avg Turnaround Time</div>
              <div className="kpi-val">{result.avgTurnaround.toFixed(2)}</div>
            </div>
            <div className="kpi-card">
              <div className="kpi-label">CPU Utilization</div>
              <div className="kpi-val" style={{ color: "var(--emerald)" }}>
                {result.cpuUtilization.toFixed(1)}%
              </div>
            </div>
            <div className="kpi-card">
              <div className="kpi-label">Context Switches</div>
              <div className="kpi-val">{result.contextSwitches}</div>
            </div>
          </section>
        )}

        <nav className="tabs">
          <button className={`tab-btn ${tab === "scheduler" ? "active" : ""}`} onClick={() => setTab("scheduler")}>
            1. CPU Scheduling &amp; Gantt
          </button>
          <button className={`tab-btn ${tab === "lifecycle" ? "active" : ""}`} onClick={() => setTab("lifecycle")}>
            2. Process State Lifecycle
          </button>
          <button className={`tab-btn ${tab === "memory" ? "active" : ""}`} onClick={() => setTab("memory")}>
            3. Paging &amp; RAM Strategies
          </button>
          <button className={`tab-btn ${tab === "deadlock" ? "active" : ""}`} onClick={() => setTab("deadlock")}>
            4. Deadlock, Banker&apos;s &amp; Threads
          </button>
        </nav>

        {tab === "scheduler" && result && (
          <>
            <div className="card">
              <div className="card-title">
                <span>Interactive Gantt Timeline (Total Makespan: {result.totalTime})</span>
                <div className="row-flex">
                  <select value={algorithm} onChange={(e) => { setAlgorithm(e.target.value); setPlaybackTick(null); }}>
                    <option value="FCFS">FCFS (First-Come, First-Served)</option>
                    <option value="SJF">SJF (Shortest Job First)</option>
                    <option value="RR">Round Robin (Preemptive)</option>
                  </select>
                  {algorithm === "RR" && (
                    <label className="row-flex" style={{ fontSize: "0.84rem" }}>
                      Quantum:
                      <input
                        type="number"
                        min="1"
                        max="20"
                        value={quantum}
                        onChange={(e) => setQuantum(Math.max(1, Number(e.target.value) || 1))}
                        style={{ width: "68px" }}
                      />
                    </label>
                  )}
                </div>
              </div>

              <div className="gantt-track">
                {result.slices.map((s, idx) => {
                  const pct = ((s.end - s.start) / result.totalTime) * 100;
                  const visible = s.start < activeTick;
                  return (
                    <div
                      key={idx}
                      className={`gantt-block ${s.pid === null ? "idle" : ""}`}
                      style={{
                        width: `${pct}%`,
                        background: procColor(s.pid),
                        opacity: visible ? 1 : 0.22
                      }}
                      title={`${s.label}: t=${s.start}..${s.end}`}
                    >
                      <span>{s.label}</span>
                      <span className="gantt-time mono">{s.start}..{s.end}</span>
                    </div>
                  );
                })}
              </div>

              <div className="row-flex" style={{ marginTop: "0.75rem", justifyContent: "space-between" }}>
                <label className="row-flex" style={{ fontSize: "0.84rem", flex: 1 }}>
                  Step Playback Tick: <strong className="mono">{activeTick} / {result.totalTime}</strong>
                  <input
                    type="range"
                    min="0"
                    max={result.totalTime}
                    value={activeTick}
                    onChange={(e) => setPlaybackTick(Number(e.target.value))}
                    style={{ flex: 1, maxWidth: "320px" }}
                  />
                </label>
                <button className="btn btn-sm" onClick={() => setPlaybackTick(null)}>Show Full Timeline</button>
              </div>
            </div>

            <div className="grid-2">
              <div className="card">
                <h3 className="card-title">Process Workload &amp; Metrics</h3>
                <table>
                  <thead>
                    <tr>
                      <th>PID</th><th>Process</th><th className="num">Arrival</th><th className="num">Burst</th>
                      <th className="num">CT</th><th className="num">TAT</th><th className="num">WT</th><th></th>
                    </tr>
                  </thead>
                  <tbody>
                    {result.metrics.map((m) => (
                      <tr key={m.pid}>
                        <td className="mono">{m.pid}</td>
                        <td>
                          <span style={{ display: "inline-block", width: 10, height: 10, borderRadius: 3, background: procColor(m.pid), marginRight: 6 }} />
                          <strong>{m.name}</strong>
                        </td>
                        <td className="num">{m.arrival}</td>
                        <td className="num">{m.burst}</td>
                        <td className="num">{m.completion}</td>
                        <td className="num">{m.tat}</td>
                        <td className="num">{m.wt}</td>
                        <td>
                          <button className="btn btn-sm" onClick={() => removeProcess(m.pid)} disabled={workload.length <= 1}>x</button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                <form onSubmit={addProcess} className="row-flex" style={{ marginTop: "0.9rem" }}>
                  <input placeholder="Name" value={newProc.name} onChange={(e) => setNewProc({ ...newProc, name: e.target.value })} style={{ width: 85 }} />
                  <input type="number" min="0" placeholder="Arr" value={newProc.arrival} onChange={(e) => setNewProc({ ...newProc, arrival: e.target.value })} style={{ width: 72 }} />
                  <input type="number" min="1" placeholder="Burst" value={newProc.burst} onChange={(e) => setNewProc({ ...newProc, burst: e.target.value })} style={{ width: 75 }} />
                  <input type="number" min="16" placeholder="Mem KB" value={newProc.memoryKb} onChange={(e) => setNewProc({ ...newProc, memoryKb: e.target.value })} style={{ width: 92 }} />
                  <button className="btn btn-primary btn-sm" type="submit">+ Add Process</button>
                </form>
              </div>

              <div className="card">
                <h3 className="card-title">Algorithm Benchmark Comparison</h3>
                <table>
                  <thead>
                    <tr><th>Algorithm</th><th className="num">Avg WT</th><th className="num">Avg TAT</th><th className="num">Switches</th><th className="num">CPU %</th></tr>
                  </thead>
                  <tbody>
                    {[
                      { label: "FCFS", r: fcfsCompare },
                      { label: "SJF", r: sjfCompare },
                      { label: `Round Robin (q=${quantum})`, r: rrCompare }
                    ].map((row) => (
                      <tr key={row.label}>
                        <td><strong>{row.label}</strong></td>
                        <td className="num">{row.r.avgWaiting.toFixed(2)}</td>
                        <td className="num">{row.r.avgTurnaround.toFixed(2)}</td>
                        <td className="num">{row.r.contextSwitches}</td>
                        <td className="num">{row.r.cpuUtilization.toFixed(1)}%</td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                <h4 style={{ margin: "1rem 0 0.45rem", fontSize: "0.9rem" }}>Transition Audit Log</h4>
                <div className="log-box mono">
                  {result.logs.map((l, i) => (
                    <div key={i}>[t={l.tick}] {l.name}: {l.from} -&gt; {l.to} ({l.reason})</div>
                  ))}
                </div>
              </div>
            </div>
          </>
        )}

        {tab === "lifecycle" && (
          <div className="grid-2">
            <div className="card">
              <h3 className="card-title">Five-State Process Lifecycle Simulator</h3>
              <div className="state-flow">
                {["NEW", "READY", "RUNNING", "WAITING", "TERMINATED"].map((st) => (
                  <div key={st} className={`state-node ${procState === st ? "active" : ""}`}>
                    {st}
                  </div>
                ))}
              </div>
              <div className="row-flex" style={{ marginTop: "1rem" }}>
                {VALID_TRANSITIONS[procState].map((tr) => (
                  <button key={tr.to} className="btn btn-primary btn-sm" onClick={() => triggerTransition(tr.to, tr.label)}>
                    {tr.label}
                  </button>
                ))}
                <button
                  className="btn btn-sm"
                  onClick={() => {
                    setProcState("NEW");
                    setLifecycleLog([{ tick: 0, msg: "Process P1 reset to NEW" }]);
                  }}
                >
                  Reset Lifecycle
                </button>
              </div>
            </div>

            <div className="card">
              <h3 className="card-title">State Transition Audit Trail</h3>
              <div className="log-box mono">
                {lifecycleLog.map((l, i) => <div key={i}>{l.msg}</div>)}
              </div>
            </div>
          </div>
        )}

        {tab === "memory" && (
          <>
            <div className="grid-2">
              <div className="card">
                <div className="card-title">
                  <span>Paging Frame Map ({paging.usedKb} / {paging.totalRamKb} KB)</span>
                  <div className="row-flex">
                    <select value={ramKb} onChange={(e) => setRamKb(Number(e.target.value))}>
                      <option value={512}>512 KB RAM</option>
                      <option value={1024}>1024 KB RAM</option>
                      <option value={2048}>2048 KB RAM</option>
                    </select>
                    <select value={pageKb} onChange={(e) => setPageKb(Number(e.target.value))}>
                      <option value={32}>32 KB Pages</option>
                      <option value={64}>64 KB Pages</option>
                      <option value={128}>128 KB Pages</option>
                    </select>
                  </div>
                </div>
                <div className="frame-grid">
                  {paging.frames.map((owner, idx) => (
                    <div
                      key={idx}
                      className={`frame-box ${owner ? "used" : ""}`}
                      style={owner ? { background: procColor(owner.pid) } : undefined}
                    >
                      <div className="mono">F{idx}</div>
                      <div>{owner ? owner.name : "FREE"}</div>
                    </div>
                  ))}
                </div>
                <p style={{ fontSize: "0.82rem", color: "var(--muted)", marginTop: "0.75rem" }}>
                  Utilization: <strong>{paging.utilizationPct.toFixed(1)}%</strong> · Internal Fragmentation:{" "}
                  <strong>{paging.internalFragKb} KB</strong> · External Fragmentation: <strong>0 KB (Paging)</strong>
                </p>
              </div>

              <div className="card">
                <h3 className="card-title">MMU Virtual-to-Physical Address Translator</h3>
                <div className="row-flex" style={{ marginBottom: "0.75rem" }}>
                  <select value={vPid} onChange={(e) => setVPid(Number(e.target.value))}>
                    {paging.allocations.map((a) => (
                      <option key={a.pid} value={a.pid}>PID {a.pid} ({a.name}, limit {a.requestedKb} KB)</option>
                    ))}
                  </select>
                  <input
                    type="number"
                    value={vAddr}
                    onChange={(e) => setVAddr(Number(e.target.value))}
                    style={{ width: 120 }}
                    placeholder="Virtual KB"
                  />
                </div>
                {translationResult.err ? (
                  <div className="badge badge-err">{translationResult.err}</div>
                ) : (
                  <div className="badge badge-ok mono">
                    VPage {translationResult.vpage} -&gt; Frame {translationResult.frame} (+{translationResult.off} KB) = Physical {translationResult.phys} KB
                  </div>
                )}

                <h4 style={{ margin: "1.1rem 0 0.45rem", fontSize: "0.9rem" }}>Process Page Tables</h4>
                <table>
                  <thead>
                    <tr><th>PID</th><th>Req</th><th>Alloc</th><th>Page -&gt; Frame</th></tr>
                  </thead>
                  <tbody>
                    {paging.allocations.map((a) => (
                      <tr key={a.pid}>
                        <td className="mono">{a.pid} ({a.name})</td>
                        <td>{a.requestedKb} KB</td>
                        <td>{a.allocatedKb} KB</td>
                        <td className="mono">{a.pageTable.map((x) => `P${x.vpage}->F${x.frame}`).join(", ")}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>

            <div className="card">
              <h3 className="card-title">Contiguous Memory Allocation Comparison (1024 KB Trace)</h3>
              {contiguous.map((b) => (
                <div key={b.strategy} style={{ marginBottom: "0.9rem" }}>
                  <div className="row-flex" style={{ justifyContent: "space-between", fontSize: "0.85rem" }}>
                    <strong>{b.strategy}</strong>
                    <span className="mono" style={{ color: "var(--muted)" }}>
                      Succeeded: {b.ok} | Failed: {b.fail} | Holes: {b.holes} | Ext Frag: {b.extFrag} KB
                    </span>
                  </div>
                  <div className="seg-bar">
                    {b.segs.map((s, idx) => (
                      <div
                        key={idx}
                        className={`seg-slice ${s.pid === null ? "free" : ""}`}
                        style={{ width: `${(s.size / 1024) * 100}%`, background: s.pid ? procColor(s.pid) : undefined }}
                      >
                        {s.pid ? `P${s.pid} (${s.size})` : `Free (${s.size})`}
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </>
        )}

        {tab === "deadlock" && (
          <div className="grid-2">
            <div className="card">
              <div className="card-title">
                <span>Deadlock Detection vs Canonical Lock Ordering</span>
                <button className={`btn btn-sm ${lockOrdered ? "btn-primary" : "btn-danger"}`} onClick={() => setLockOrdered(!lockOrdered)}>
                  {lockOrdered ? "Mode: Ordered Locks (A -> B)" : "Mode: Circular Wait (Deadlock)"}
                </button>
              </div>
              {!lockOrdered ? (
                <div className="log-box mono">
                  <div className="badge badge-err" style={{ marginBottom: "0.5rem" }}>WAIT-FOR CYCLE DETECTED: P1 -&gt; P2 -&gt; P1</div>
                  <div>Thread 1: lock(Mutex_A) [OK] -&gt; try_lock(Mutex_B) [BLOCKED]</div>
                  <div>Thread 2: lock(Mutex_B) [OK] -&gt; try_lock(Mutex_A) [BLOCKED]</div>
                  <div style={{ marginTop: "0.45rem", color: "#fbbf24" }}>
                    All 4 Coffman conditions hold: Mutual Exclusion, Hold &amp; Wait, No Preemption, Circular Wait.
                  </div>
                </div>
              ) : (
                <div className="log-box mono">
                  <div className="badge badge-ok" style={{ marginBottom: "0.5rem" }}>DEADLOCK PREVENTED: ZERO CYCLES</div>
                  <div>Thread 1: lock(Mutex_A) -&gt; lock(Mutex_B) -&gt; release(B, A) [COMPLETED]</div>
                  <div>Thread 2: lock(Mutex_A) -&gt; lock(Mutex_B) -&gt; release(B, A) [COMPLETED]</div>
                  <div style={{ marginTop: "0.45rem", color: "#34d399" }}>
                    Canonical lock hierarchy breaks Circular Wait permanently.
                  </div>
                </div>
              )}
            </div>

            <div className="card">
              <div className="card-title">
                <span>Banker&apos;s Algorithm Safety Analyzer</span>
                <button
                  className="btn btn-sm"
                  onClick={() =>
                    setBankersAvail((prev) => (prev[0] === 3 ? [1, 0, 0] : [3, 3, 2]))
                  }
                >
                  Toggle Available Vector ([{bankersAvail.join(", ")}])
                </button>
              </div>
              <p style={{ fontSize: "0.85rem", color: "var(--muted)" }}>
                Available Resources: <strong className="mono">[{bankersAvail.join(", ")}]</strong>
              </p>
              {bankers.isSafe ? (
                <div className="badge badge-ok mono">
                  SAFE STATE — Sequence: {bankers.safeSequence.join(" -> ")}
                </div>
              ) : (
                <div className="badge badge-err mono">
                  UNSAFE STATE — Potential deadlock; request must wait
                </div>
              )}
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
