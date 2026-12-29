# Solar Sling

A one-thumb **orbital gravity-slingshot arcade game** written in [Crush](https://github.com/nixpt/crush-ast), packaged with a lean Android `NativeActivity` host that executes the **precompiled CVM1 bytecode (`solar_sling_app.cvm1`) directly on `crush-vm::PortableVm`**.

Built as a clean contrast to MuseRunner (which runs only a single `gm_rng_kinds` helper in Crush while keeping the loop, physics, HTML scene builder, and Noonoo renderer in Rust). In Solar Sling, **all game state, deterministic integer physics, procedural star generation, collision, AI autopilot, scoring, and combos live in Crush**, behind a **single capability: `sling.frame`**.

## Architecture

| File | Purpose |
|---|---|
| `game.crush` / `game.cvm1` | Headless pure Crush simulation + self-playing 10-sector demo (`5,182` instructions, `6,459` bytes) |
| `solar_sling_app.crush` / `solar_sling_app.cvm1` | Live interactive game loop compiled to CVM1 (`8,519` instructions, `9,575` bytes, manifest `.cap sling.frame` only) |
| `android_host/` | Minimal Rust `NativeActivity` shell (`crush-vm` `default-features = false`, no `crush-frontend`, no `crush-cast`, no `noonoo`, no `regex`) with direct RGBA/RGB565 framebuffer rendering |

### Star & Hazard Types
- **Normal (teal):** steady orbit, safe baseline
- **Reverse (coral):** counter-spinning binary star (sector 2+)
- **Crumble (sandstone):** breaks after its fuse arc runs out (sector 3+)
- **Prism (gold):** 2× latch & shard score multiplier
- **Eclipse (violet):** rotating crimson hazard arc (sector 4+)

### Fixed-Point Math (Zero-Drift Across Backends)
- **PRNG:** Park–Miller MINSTD LCG (`48271 / 2147483647`), max product `1.036e14` — bit-exact in both signed `i64` and IEEE-754 `float64`
- **Trig:** Bhaskara I integer sine/cosine in decidegrees (`[0, 3599]`) and milli-units (`[-1000, 1000]`)
- **Capture detection:** perpendicular distance from the target star center to the probe's tangent velocity ray rewards true grazing slingshots with `PERFECT` combo multipliers

## Run Headless on Crush VM

```bash
# Compile & run with crush-ast's crushc / crush-run
crushc game.crush -o game.cvm1
crush-run run game.cvm1 < /dev/null
```

Expected output (`seed=42077`):

```text
SOLAR SLING — Crush VM headless playthrough (seed=42077)
sector 1 kind=0 pos=(315,180) PERFECT fly=17t shard=0 combo=x1 +185 score=185 crumble=0 ecl=0@0
sector 2 kind=3 pos=(505,208) PERFECT fly=16t shard=0 combo=x2 +780 score=965 crumble=0 ecl=0@0
...
SUMMARY sectors=10 score=13050 perfects=10 shards=0 launches=10 fails=0
```

## Run the Host Soak Test

```bash
cargo test --manifest-path android_host/Cargo.toml
```

Verifies `5,001` consecutive live CVM1 frames (AI + game-over retries + single `sling.frame` capability) plus multi-resolution/multi-format rendering (`RGBA_8888`, `RGBX_8888`, `BGRA_8888`, `RGB_565` with padded strides).

## Build the Android APK

Requires Android SDK (`build-tools;35.0.0`, `platforms;android-35`), NDK r28c (`28.2.13676358`), Rust target `aarch64-linux-android`, and the sibling `crush-ast` checkout (`crush-vm` path dependency in `android_host/Cargo.toml`):

```bash
./android_host/build_apk.sh
```

Produces a stripped, `BIND_NOW`, 16 KB page-aligned (`-Wl,-z,max-page-size=16384` + `zipalign -P 16`), zero-permission, v2 + v3 signed `arm64-v8a` APK (`v1.0.1`, ~1.8 MB uncompressed).

### Debug Notes (v1.0.1)
- Sets `Quotas::max_wall_time_ms = u64::MAX` (overrides `crush-vm`'s 30s default deadline so the game loop runs indefinitely).
- Renders to an internal 420p-capped RGBA scratch buffer and safely converts/blits into `RGBA_8888`, `RGBX_8888`, `BGRA_8888`, or `RGB_565` native windows.
- Logs lifecycle events, buffer format, VM errors, and panics to logcat under tag `SolarSling`.
- Note: verified via host soak tests and APK/ELF audits; physical device testing is pending.
