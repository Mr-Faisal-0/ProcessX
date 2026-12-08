export const INITIAL_WORKLOAD = [
  { id: 1, name: "P1", arrival: 0, burst: 5, memoryKb: 128 },
  { id: 2, name: "P2", arrival: 1, burst: 3, memoryKb: 192 },
  { id: 3, name: "P3", arrival: 2, burst: 4, memoryKb: 256 }
];

export function runSchedulerJS(specs, algorithm, quantum = 2) {
  if (!specs.length) return null;
  const q = Math.max(1, Number(quantum) || 2);
  const slots = specs.map((s, idx) => ({
    pid: idx + 1,
    name: s.name,
    arrival: Number(s.arrival) || 0,
    burst: Math.max(1, Number(s.burst) || 1),
    remaining: Math.max(1, Number(s.burst) || 1),
    memoryKb: Math.max(1, Number(s.memoryKb) || 64),
    start: null,
    completion: null,
    admitted: false
  }));

  const arrivalOrder = slots.map((_, i) => i).sort((a, b) =>
    slots[a].arrival - slots[b].arrival || slots[a].pid - slots[b].pid
  );

  const readyQueue = [];
  const slices = [];
  const logs = [];
  let time = 0;
  let completed = 0;
  let prevPid = null;
  let contextSwitches = 0;
  let busyTime = 0;

  const admit = (now) => {
    for (const idx of arrivalOrder) {
      if (!slots[idx].admitted && slots[idx].arrival <= now) {
        slots[idx].admitted = true;
        readyQueue.push(idx);
        logs.push({ tick: now, pid: slots[idx].pid, name: slots[idx].name, from: "NEW", to: "READY", reason: "Admitted to ready queue" });
      }
    }
  };

  const pushSlice = (pid, label, start, end) => {
    if (start >= end) return;
    const last = slices[slices.length - 1];
    if (last && last.pid === pid && last.end === start) {
      last.end = end;
    } else {
      slices.push({ pid, label, start, end });
    }
  };

  admit(time);

  while (completed < slots.length) {
    if (!readyQueue.length) {
      const nextArrival = Math.min(
        ...arrivalOrder.filter((i) => !slots[i].admitted).map((i) => slots[i].arrival)
      );
      if (nextArrival > time) {
        pushSlice(null, "IDLE", time, nextArrival);
        time = nextArrival;
      }
      admit(time);
      continue;
    }

    let nextIdx;
    if (algorithm === "SJF") {
      let bestPos = 0;
      for (let i = 1; i < readyQueue.length; i++) {
        const c = slots[readyQueue[i]];
        const b = slots[readyQueue[bestPos]];
        if (c.burst < b.burst || (c.burst === b.burst && c.arrival < b.arrival)) {
          bestPos = i;
        }
      }
      nextIdx = readyQueue.splice(bestPos, 1)[0];
    } else {
      nextIdx = readyQueue.shift();
    }

    const slot = slots[nextIdx];
    if (prevPid !== null && prevPid !== slot.pid) {
      contextSwitches += 1;
    }
    prevPid = slot.pid;
    if (slot.start === null) slot.start = time;
    logs.push({ tick: time, pid: slot.pid, name: slot.name, from: "READY", to: "RUNNING", reason: "Dispatched to CPU" });

    const runFor = algorithm === "RR" ? Math.min(slot.remaining, q) : slot.remaining;
    const start = time;
    const end = time + runFor;
    pushSlice(slot.pid, slot.name, start, end);
    slot.remaining -= runFor;
    busyTime += runFor;
    time = end;

    admit(time);

    if (slot.remaining === 0) {
      slot.completion = time;
      completed += 1;
      logs.push({ tick: time, pid: slot.pid, name: slot.name, from: "RUNNING", to: "TERMINATED", reason: "CPU burst completed" });
    } else {
      readyQueue.push(nextIdx);
      logs.push({ tick: time, pid: slot.pid, name: slot.name, from: "RUNNING", to: "READY", reason: "Quantum expired / preempted" });
    }
  }

  const metrics = slots.map((s) => {
    const tat = s.completion - s.arrival;
    const wt = tat - s.burst;
    const rt = s.start - s.arrival;
    return {
      pid: s.pid,
      name: s.name,
      arrival: s.arrival,
      burst: s.burst,
      start: s.start,
      completion: s.completion,
      tat,
      wt,
      rt
    };
  });

  const n = metrics.length;
  return {
    algorithm,
    slices,
    metrics,
    logs,
    avgWaiting: metrics.reduce((a, b) => a + b.wt, 0) / n,
    avgTurnaround: metrics.reduce((a, b) => a + b.tat, 0) / n,
    cpuUtilization: time > 0 ? (busyTime / time) * 100 : 0,
    contextSwitches,
    totalTime: time
  };
}

export function simulatePagingJS(specs, totalRamKb = 1024, pageSizeKb = 64) {
  const frameCount = Math.floor(totalRamKb / pageSizeKb);
  const frames = Array(frameCount).fill(null);
  const allocations = [];
  const failed = [];

  specs.forEach((p, idx) => {
    const pid = idx + 1;
    const req = Math.max(1, Number(p.memoryKb) || 64);
    const pagesNeeded = Math.ceil(req / pageSizeKb);
    const freeFrames = [];
    for (let i = 0; i < frames.length && freeFrames.length < pagesNeeded; i++) {
      if (frames[i] === null) freeFrames.push(i);
    }
    if (freeFrames.length < pagesNeeded) {
      failed.push({ pid, name: p.name, requestedKb: req });
      return;
    }
    const pageTable = freeFrames.map((f, vp) => {
      frames[f] = { pid, name: p.name };
      return { vpage: vp, frame: f };
    });
    const allocKb = pagesNeeded * pageSizeKb;
    allocations.push({
      pid,
      name: p.name,
      requestedKb: req,
      allocatedKb: allocKb,
      internalFragKb: allocKb - req,
      pageTable
    });
  });

  const usedFrames = frames.filter(Boolean).length;
  return {
    totalRamKb,
    pageSizeKb,
    frameCount,
    frames,
    allocations,
    failed,
    usedKb: usedFrames * pageSizeKb,
    utilizationPct: frameCount ? (usedFrames / frameCount) * 100 : 0,
    internalFragKb: allocations.reduce((s, a) => s + a.internalFragKb, 0)
  };
}

export function compareContiguousJS(totalRamKb = 1024) {
  const ops = [
    { type: "alloc", pid: 1, size: 200 },
    { type: "alloc", pid: 2, size: 150 },
    { type: "alloc", pid: 3, size: 300 },
    { type: "alloc", pid: 4, size: 180 },
    { type: "free", pid: 2 },
    { type: "free", pid: 4 },
    { type: "alloc", pid: 5, size: 120 },
    { type: "alloc", pid: 6, size: 170 },
    { type: "alloc", pid: 7, size: 220 }
  ];

  return ["First-Fit", "Best-Fit", "Worst-Fit"].map((strategy) => {
    let segs = [{ start: 0, size: totalRamKb, pid: null }];
    let ok = 0;
    let fail = 0;

    for (const op of ops) {
      if (op.type === "alloc") {
        const cands = segs
          .map((s, i) => ({ s, i }))
          .filter((x) => x.s.pid === null && x.s.size >= op.size);
        let chosen = null;
        if (cands.length) {
          if (strategy === "First-Fit") chosen = cands[0].i;
          else if (strategy === "Best-Fit") chosen = cands.reduce((a, b) => (b.s.size < a.s.size ? b : a)).i;
          else chosen = cands.reduce((a, b) => (b.s.size > a.s.size ? b : a)).i;
        }
        if (chosen === null) {
          fail++;
        } else {
          const seg = segs[chosen];
          const rep = [{ start: seg.start, size: op.size, pid: op.pid }];
          if (seg.size > op.size) {
            rep.push({ start: seg.start + op.size, size: seg.size - op.size, pid: null });
          }
          segs.splice(chosen, 1, ...rep);
          ok++;
        }
      } else {
        segs.forEach((s) => { if (s.pid === op.pid) s.pid = null; });
        const merged = [];
        for (const s of segs) {
          const last = merged[merged.length - 1];
          if (last && last.pid === null && s.pid === null) last.size += s.size;
          else merged.push({ ...s });
        }
        segs = merged;
      }
    }

    const holes = segs.filter((s) => s.pid === null).map((s) => s.size);
    const freeKb = holes.reduce((a, b) => a + b, 0);
    const largest = holes.length ? Math.max(...holes) : 0;
    return {
      strategy,
      ok,
      fail,
      freeKb,
      holes: holes.length,
      largestHole: largest,
      extFrag: Math.max(0, freeKb - largest),
      segs
    };
  });
}

export function checkBankersJS(alloc, maxNeed, available) {
  const n = alloc.length;
  const m = available.length;
  const work = [...available];
  const finish = Array(n).fill(false);
  const seq = [];
  const need = alloc.map((row, i) => row.map((v, j) => Math.max(0, maxNeed[i][j] - v)));

  let progressed = true;
  while (progressed) {
    progressed = false;
    for (let i = 0; i < n; i++) {
      if (!finish[i] && need[i].every((nd, j) => nd <= work[j])) {
        for (let j = 0; j < m; j++) work[j] += alloc[i][j];
        finish[i] = true;
        seq.push(`P${i + 1}`);
        progressed = true;
      }
    }
  }
  return { isSafe: finish.every(Boolean), seq, work };
}
