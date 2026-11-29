# Performance baseline

MiraclePay v0.0.1 — load/perf pass (Wave 28), measured 2026-11-26.

## Tool

`scripts/load-test.mjs` — zero-dependency Node load generator
(concurrency + duration, status counts, p50/p95/p99). It refuses
non-localhost targets unless `--allow-remote` is given.

```bash
node scripts/load-test.mjs --url http://localhost:8080 --path /health \
  --concurrency 20 --seconds 20
```

## Environment (read the caveats before quoting numbers)

- **Debug build** (`cargo build`, unoptimised) of `miraclepay-api`,
  in-memory mode, on a **shared, throttled VM** (1.5 shared vCPU).
  The load generator ran on the same VM, competing for the same CPU.
- Run-to-run throughput varied by >3× with neighbour load
  (`/health`: 3,693 req/s in one run, 1,018 req/s in another).
  **These figures are regression floors for this environment, not
  production capacity claims.** Re-measure with a release build on
  the target host before quoting capacity.

## Measured

| Scenario | Throughput | p50 | p95 | Errors |
|---|---|---|---|---|
| `GET /health`, c=20, 15 s | 3,693 req/s | 2.2 ms | 34.3 ms | 0 / 55,513 |
| `GET /openapi.json` (31.6 KB), c=20, 10 s, before cache | 156 req/s | 112.8 ms | 216.9 ms | 0 / 1,591 |
| `GET /openapi.json`, c=20, 10 s, after cache | 164 req/s | 106.4 ms | 208.6 ms | 0 / 1,650 |
| Single request, idle | — | /health ≈ 1.5–4 ms, /openapi.json ≈ 5–8 ms | — | — |

## Finding & fix

The spec document was **rebuilt from the route table on every
request**. It is now built once and cached (`openapi::spec_cached`,
Wave 28) — strictly less CPU and allocation per request; the
concurrent numbers above are too environment-noisy to show the
difference, but single-request cost is bounded by serialising a
31.6 KB document, and construction cost no longer scales with load.

## Notes for production measurement

- Build `--release`; run the generator on a *different* host.
- Authenticated list endpoints are the realistic hot path; measure
  those with a seeded dataset (Wave 46 adds a seed/demo mode).
- Rate limits (Wave 12) cap `/api/*` at 600 req/min per client IP —
  by design, load tests against `/api/*` from one IP will see 429s;
  that is the limiter working, not an error budget breach.

## Release-build benchmark (indicative) — Challenge Wave 8

The Wave 28 numbers above are a **debug** build. This section
repeats the measurement against the shipped artefact itself.

**Method (reproduce it exactly):**

1. Download the v0.0.4 release tarball
   (`miraclepay-v0.0.4-linux-x86_64.tar.gz`, 11,229,053 bytes)
   from the GitHub Release and unpack it — the binaries inside
   are the release-profile builds CI produced (that release
   predates the Wave 8 strip step, so its `miraclepay-api` is
   34,276,336 bytes on disk, unstripped).
2. Boot it in-memory on this VM:
   `PORT=18098 PLUGINS_DIR=plugins ./miraclepay-api`
3. Run the repo's own gates against it:
   `LOAD_BASE=http://127.0.0.1:18098 bash scripts/load-smoke.sh`
   (250 requests), then
   `node scripts/load-test.mjs --url http://127.0.0.1:18098 --path /health --concurrency 20 --seconds 15`.

**Measured on 2026-11-29, on this VM:**

| Metric | Result |
|---|---|
| Load smoke (`scripts/load-smoke.sh`) | OK — 250 requests, 0 failures |
| `GET /health`, c=20, 15 s (`scripts/load-test.mjs`) | 54,299 requests, **3,619.7 req/s**, 0 errors |
| Latency, same run | p50 1.8 ms · p95 32.3 ms · p99 70.5 ms · max 370.7 ms |
| Resident memory at idle (`ps` RSS, two boots) | 11,568 KB and 11,668 KB (~11 MB) |
| Startup to first `/health` answer | ~157 ms (10 ms polling loop, so ±10 ms) |

**Honest label: indicative only.** This is a shared, throttled
VM (1.5 shared vCPU) and the load generator ran on the same
machine as the server, competing for the same CPU — the same
caveats as the Wave 28 section, which saw >3× run-to-run
variance on this host. Treat these as a regression floor and a
footprint proof (the ~11 MB RSS is what grounds the README's
512 MB minimum spec), not as production capacity. Re-measure
with the generator on a different host before quoting capacity
to anyone.
