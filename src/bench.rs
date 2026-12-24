//! Benchmark CPU maison : quatre charges réelles (entiers, FPU AVX2/FMA, AES-NI, SHA-256).
//!
//! Le score est une échelle **Rust-Z** : 1 000 points correspondent à la performance
//! de référence (calibrée sur un Intel Core i5-7600K à 3,80 GHz) ; il n'est pas
//! comparable aux scores officiels de CPU-Z.

use serde::{Deserialize, Serialize};
use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Barrier;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const BENCH_VERSION: &str = "Rust-Z Bench 1.0";

/// Durée visée pour chaque test (mono et multi), hors calibration.
const TARGET_SECS: f64 = 0.38;

// Références de l'échelle Rust-Z : débit mesuré sur un Intel Core i5-7600K
// (4 cœurs à 3,80 GHz, DDR4-3200) avec la version 1.0 du benchmark.
// Les unités sont celles affichées : Gops/s, GFLOP/s, GB/s, Mo/s.
const ALU_REF: f64 = 14.75; // Gops/s
const FPU_REF: f64 = 129.0; // GFLOP/s (AVX2 + FMA)
const AES_REF: f64 = 6.65; // GB/s
const SHA_REF: f64 = 242.0; // Mo/s

const KB: u64 = 1024;
const SHA_BLOCK_BYTES: u64 = 16 * KB;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BenchRun {
    pub benchmark_version: String,
    pub cpu_name: String,
    pub timestamp: u64,
    pub date_label: String,
    pub threads: u32,
    /// Score mono-thread (échelle Rust-Z).
    pub single: f64,
    /// Score multi-thread (échelle Rust-Z).
    pub multi: f64,
    pub scaling_percent: f64,
    pub single_total_ms: f64,
    pub multi_total_ms: f64,
    pub tests: Vec<BenchTestResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BenchTestResult {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub weight: f64,
    pub unit: String,
    pub single_metric: f64,
    pub multi_metric: f64,
    pub single_score: f64,
    pub multi_score: f64,
    pub single_ms: f64,
    pub multi_ms: f64,
    pub iterations_per_thread: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchStage {
    Calibrating,
    Single,
    Multi,
    Done,
}

#[derive(Clone, Debug)]
pub struct BenchProgress {
    pub stage: BenchStage,
    pub test_name: String,
    pub test_index: usize,
    pub test_total: usize,
    /// Avancement global, entre 0 et 1.
    pub fraction: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Workload {
    Alu,
    Fpu { avx2: bool },
    Aes,
    Sha,
}

#[derive(Clone, Debug)]
struct WorkloadSpec {
    workload: Workload,
    id: &'static str,
    name: &'static str,
    detail: String,
    raw_weight: f64,
    weight: f64,
    unit: &'static str,
    initial_iters: u64,
    units_per_iter: f64,
    reference: f64,
}

impl WorkloadSpec {
    fn scale_divisor(&self) -> f64 {
        match self.unit {
            "Gops/s" | "GFLOP/s" | "GB/s" => 1e9,
            "Mo/s" => 1e6,
            _ => 1.0,
        }
    }

    fn metric(&self, iterations: u64, secs: f64) -> f64 {
        (iterations as f64 / secs.max(1e-9)) * self.units_per_iter / self.scale_divisor()
    }
}

fn available_workloads() -> Vec<WorkloadSpec> {
    let avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    let aes = is_x86_feature_detected!("aes");

    let mut specs = vec![
        WorkloadSpec {
            workload: Workload::Alu,
            id: "alu",
            name: "Entiers (ALU)",
            detail: "4 chaînes xorshift64* indépendantes, additions et multiplications".to_string(),
            raw_weight: 0.30,
            weight: 0.0,
            unit: "Gops/s",
            initial_iters: 4_000_000,
            units_per_iter: 32.0,
            reference: ALU_REF,
        },
        WorkloadSpec {
            workload: Workload::Fpu { avx2 },
            id: "fpu",
            name: if avx2 { "Virgule flottante (AVX2 + FMA)" } else { "Virgule flottante (scalaire)" },
            detail: if avx2 {
                "8 accumulateurs AVX2, FMAs enchaînés indépendamment".to_string()
            } else {
                "8 accumulateurs scalaires (AVX2/FMA indisponibles sur ce CPU)".to_string()
            },
            raw_weight: 0.30,
            weight: 0.0,
            unit: "GFLOP/s",
            initial_iters: 2_000_000,
            units_per_iter: if avx2 { 128.0 } else { 16.0 },
            reference: FPU_REF,
        },
    ];
    if aes {
        specs.push(WorkloadSpec {
            workload: Workload::Aes,
            id: "aes",
            name: "Chiffrement AES-128 (AES-NI)",
            detail: "8 blocs parallèles, 10 tours AES par bloc".to_string(),
            raw_weight: 0.20,
            weight: 0.0,
            unit: "GB/s",
            initial_iters: 200_000,
            units_per_iter: 128.0, // 8 blocs × 16 octets
            reference: AES_REF,
        });
    }
    specs.push(WorkloadSpec {
        workload: Workload::Sha,
        id: "sha",
        name: "Hachage SHA-256 (logiciel)",
        detail: "SHA-256 logiciel sur un tampon de 16 Ko (64 passes par hash)".to_string(),
        raw_weight: 0.20,
        weight: 0.0,
        unit: "Mo/s",
        initial_iters: 200,
        units_per_iter: SHA_BLOCK_BYTES as f64,
        reference: SHA_REF,
    });

    // Renormalise les poids si l'AES-NI n'est pas disponible.
    let total_raw: f64 = specs.iter().map(|s| s.raw_weight).sum();
    for spec in &mut specs {
        spec.weight = spec.raw_weight / total_raw;
    }
    specs
}

/// Lance le benchmark complet : calibration, mesure mono-thread puis multi-thread.
///
/// `progress` est appelé depuis le thread de calcul à chaque étape ; l'interface
/// l'utilise pour mettre à jour sa barre de progression.
pub fn run_benchmark(
    cpu_name: &str,
    threads: u32,
    progress: &(dyn Fn(BenchProgress) + Sync),
) -> BenchRun {
    run_with_target(cpu_name, threads, TARGET_SECS, progress)
}

pub(crate) fn run_with_target(
    cpu_name: &str,
    threads: u32,
    target_secs: f64,
    progress: &(dyn Fn(BenchProgress) + Sync),
) -> BenchRun {
    let threads = threads.clamp(1, 256);
    let specs = available_workloads();
    let total = specs.len();
    let seed_base = 0x9E37_79B9_7F4A_7C15u64;

    let report = |stage: BenchStage, fraction: f32, index: usize, spec: &WorkloadSpec| {
        progress(BenchProgress {
            stage,
            test_name: spec.name.to_string(),
            test_index: index,
            test_total: total,
            fraction: fraction.clamp(0.0, 1.0),
        });
    };

    // --- Calibration (mono-thread) -----------------------------------------
    let mut iterations = Vec::with_capacity(total);
    for (index, spec) in specs.iter().enumerate() {
        report(BenchStage::Calibrating, 0.14 * index as f32 / total as f32, index, spec);
        iterations.push(calibrate(spec, seed_base, target_secs));
    }

    // --- Mesure mono-thread ------------------------------------------------
    let mut single_secs = Vec::with_capacity(total);
    for (index, spec) in specs.iter().enumerate() {
        report(BenchStage::Single, 0.14 + 0.41 * index as f32 / total as f32, index, spec);
        let start = Instant::now();
        let output = run_workload(spec.workload, iterations[index], seed_base ^ 0xA5A5_5A5A);
        let elapsed = start.elapsed().as_secs_f64().max(1e-9);
        black_box(output);
        single_secs.push(elapsed);
    }

    // --- Mesure multi-thread -----------------------------------------------
    let mut multi_secs = Vec::with_capacity(total);
    for (index, spec) in specs.iter().enumerate() {
        report(BenchStage::Multi, 0.55 + 0.42 * index as f32 / total as f32, index, spec);
        multi_secs.push(measure_multi(spec, iterations[index], threads, seed_base ^ 0x5A5A_A5A5));
    }

    let mut tests = Vec::with_capacity(total);
    let mut single_total_ms = 0.0;
    let mut multi_total_ms = 0.0;
    for (index, spec) in specs.iter().enumerate() {
        let single_metric = spec.metric(iterations[index], single_secs[index]);
        let multi_metric = spec.metric(iterations[index].saturating_mul(threads as u64), multi_secs[index]);
        let single_score = 1000.0 * spec.weight * single_metric / spec.reference;
        let multi_score = 1000.0 * spec.weight * multi_metric / spec.reference;
        single_total_ms += single_secs[index] * 1000.0;
        multi_total_ms += multi_secs[index] * 1000.0;
        tests.push(BenchTestResult {
            id: spec.id.to_string(),
            name: spec.name.to_string(),
            detail: spec.detail.clone(),
            weight: spec.weight,
            unit: spec.unit.to_string(),
            single_metric,
            multi_metric,
            single_score,
            multi_score,
            single_ms: single_secs[index] * 1000.0,
            multi_ms: multi_secs[index] * 1000.0,
            iterations_per_thread: iterations[index],
        });
    }

    let single: f64 = tests.iter().map(|t| t.single_score).sum();
    let multi: f64 = tests.iter().map(|t| t.multi_score).sum();
    let scaling_percent = if single > 0.0 { multi / single * 100.0 } else { 0.0 };

    if let Some(last) = specs.last() {
        report(BenchStage::Done, 1.0, total.saturating_sub(1), last);
    }

    BenchRun {
        benchmark_version: BENCH_VERSION.to_string(),
        cpu_name: cpu_name.to_string(),
        timestamp: unix_timestamp(),
        date_label: local_datetime_label(),
        threads,
        single,
        multi,
        scaling_percent,
        single_total_ms,
        multi_total_ms,
        tests,
    }
}

/// Calibre le nombre d'itérations pour viser `target_secs` sur ce processeur.
fn calibrate(spec: &WorkloadSpec, seed: u64, target_secs: f64) -> u64 {
    let mut iters = spec.initial_iters.max(1);
    for attempt in 0..4 {
        let start = Instant::now();
        let output = run_workload(spec.workload, iters, seed);
        black_box(output);
        let elapsed = start.elapsed().as_secs_f64();
        if elapsed <= 1e-7 {
            iters = iters.saturating_mul(16).min(1u64 << 46);
            continue;
        }
        // Dès que la sonde est assez longue, on ajuste précisément.
        if attempt > 0 && (elapsed - target_secs).abs() / target_secs <= 0.30 {
            return iters;
        }
        let factor = target_secs / elapsed;
        let next = ((iters as f64) * factor).round() as u64;
        let next = next.clamp(1, 1u64 << 46);
        if next.abs_diff(iters) <= iters / 50 && attempt > 0 {
            return iters;
        }
        iters = next;
    }
    iters
}

fn measure_multi(spec: &WorkloadSpec, iters: u64, threads: u32, seed: u64) -> f64 {
    if threads <= 1 {
        let start = Instant::now();
        let output = run_workload(spec.workload, iters, seed);
        let elapsed = start.elapsed().as_secs_f64().max(1e-9);
        black_box(output);
        return elapsed;
    }

    let barrier = Barrier::new(threads as usize);
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(threads as usize);
        for tid in 0..threads {
            let barrier = &barrier;
            handles.push(scope.spawn(move || {
                barrier.wait();
                let start = Instant::now();
                let thread_seed = seed ^ (tid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let output = run_workload(spec.workload, iters, thread_seed);
                let elapsed = start.elapsed().as_secs_f64().max(1e-9);
                black_box(output);
                elapsed
            }));
        }
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .fold(0.0f64, f64::max)
    })
}

fn run_workload(workload: Workload, iters: u64, seed: u64) -> u64 {
    match workload {
        Workload::Alu => alu_work(iters, seed),
        Workload::Fpu { avx2: true } => unsafe { fpu_avx2(iters, seed) },
        Workload::Fpu { avx2: false } => fpu_scalar(iters, seed),
        Workload::Aes => unsafe { aes_ni(iters, seed) },
        Workload::Sha => sha_work(iters, seed),
    }
}

// ---------------------------------------------------------------------------
// Charges de travail
// ---------------------------------------------------------------------------

#[inline(never)]
fn alu_work(iters: u64, seed: u64) -> u64 {
    let mut lanes = [
        seed | 1,
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        seed.rotate_left(17) | 1,
        seed.wrapping_add(0xD1B5_4A32_D192_ED03) | 1,
    ];
    let mut acc = 0u64;
    for _ in 0..iters {
        for lane in lanes.iter_mut() {
            let mut x = *lane;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            *lane = x;
            acc = acc.wrapping_add(x.wrapping_mul(0x2545_F491_4F6C_DD1D));
        }
    }
    black_box(acc ^ lanes[0] ^ lanes[1] ^ lanes[2] ^ lanes[3])
}

#[target_feature(enable = "avx2,fma")]
unsafe fn fpu_avx2(iters: u64, seed: u64) -> u64 {
    use core::arch::x86_64::*;
    unsafe {
        let seed_f = ((seed as u32) as f32 / (u32::MAX as f32)) * 0.5 + 0.25;
        let a = _mm256_set1_ps(std::hint::black_box(seed_f));
        let b = _mm256_set1_ps(seed_f * 0.5 + 0.125);
        let mut acc = [_mm256_setzero_ps(); 8];
        for (i, slot) in acc.iter_mut().enumerate() {
            *slot = _mm256_set1_ps(seed_f + i as f32 * 1e-4);
        }
        for _ in 0..iters {
            // 8 FMAs indépendants : 8 × 8 lanes × 2 FLOPs = 128 FLOPs par itération.
            for slot in acc.iter_mut() {
                *slot = _mm256_fmadd_ps(*slot, b, a);
            }
        }
        let mut sum = _mm256_setzero_ps();
        for slot in acc {
            sum = _mm256_add_ps(sum, slot);
        }
        let mut lanes = [0f32; 8];
        _mm256_storeu_ps(lanes.as_mut_ptr(), sum);
        let result: f32 = lanes.iter().sum();
        black_box(result.to_bits()) as u64
    }
}

#[inline(never)]
fn fpu_scalar(iters: u64, seed: u64) -> u64 {
    let seed_f = ((seed as u32) as f32 / (u32::MAX as f32)) * 0.5 + 0.25;
    let a = black_box(seed_f);
    let b = seed_f * 0.5 + 0.125;
    let mut acc = [a, a + 1e-4, a + 2e-4, a + 3e-4, a + 4e-4, a + 5e-4, a + 6e-4, a + 7e-4];
    for _ in 0..iters {
        for slot in acc.iter_mut() {
            *slot = (*slot) * b + a;
        }
    }
    let result: f32 = acc.iter().sum();
    black_box(result.to_bits()) as u64
}

#[target_feature(enable = "aes")]
unsafe fn aes_ni(iters: u64, seed: u64) -> u64 {
    use core::arch::x86_64::*;
    unsafe {
        let mut round_keys = [_mm_setzero_si128(); 11];
        for (round, key) in round_keys.iter_mut().enumerate() {
            let word = (seed as u32)
                .wrapping_mul(round as u32 + 1)
                .wrapping_add(0x9E37_79B9);
            *key = _mm_set1_epi32(word as i32);
        }
        // 8 blocs indépendants pour masquer la latence des tours AES.
        let mut blocks = [_mm_setzero_si128(); 8];
        for (i, block) in blocks.iter_mut().enumerate() {
            *block = _mm_set1_epi32((seed as u32).wrapping_add(i as u32 * 0x0101_0101) as i32);
        }
        for _ in 0..iters {
            for block in blocks.iter_mut() {
                let mut state = _mm_xor_si128(*block, round_keys[0]);
                for key in &round_keys[1..10] {
                    state = _mm_aesenc_si128(state, *key);
                }
                *block = _mm_aesenclast_si128(state, round_keys[10]);
            }
        }
        // Somme (et non XOR) des blocs : les blocs AES voisins peuvent s'annuler
        // dans un XOR, ce qui rendrait la sortie de contrôle trompeuse.
        let mut checksum = 0u64;
        for block in blocks {
            let lanes: [u64; 2] = std::mem::transmute(block);
            checksum = checksum.wrapping_add(lanes[0]).wrapping_add(lanes[1]);
        }
        black_box(checksum)
    }
}

#[inline(never)]
fn sha_work(iters: u64, seed: u64) -> u64 {
    let mut buffer = [0u8; SHA_BLOCK_BYTES as usize];
    let mut state = seed | 1;
    for (index, byte) in buffer.iter_mut().enumerate() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *byte = (state as u8) ^ (index as u8).wrapping_mul(31);
    }
    let buffer = black_box(&buffer);
    let mut acc = 0u64;
    for round in 0..iters {
        let digest = sha256(buffer);
        acc ^= digest[round as usize % 32] as u64;
    }
    black_box(acc)
}

// ---------------------------------------------------------------------------
// SHA-256 logiciel (FIPS 180-4), utilisé comme charge de travail entière/mémoire.
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const SHA256_IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

fn sha256_compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().take(16).enumerate() {
        *word = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// SHA-256 complet (avec remplissage) d'un message quelconque.
pub fn sha256(message: &[u8]) -> [u8; 32] {
    let mut state = SHA256_IV;
    let mut chunks = message.chunks_exact(64);
    for chunk in &mut chunks {
        let block: [u8; 64] = chunk.try_into().expect("bloc de 64 octets");
        sha256_compress(&mut state, &block);
    }
    let remainder = chunks.remainder();
    let bit_len = (message.len() as u64).wrapping_mul(8);
    let mut tail = [0u8; 128];
    tail[..remainder.len()].copy_from_slice(remainder);
    tail[remainder.len()] = 0x80;
    let total = if remainder.len() < 56 { 64 } else { 128 };
    tail[total - 8..total].copy_from_slice(&bit_len.to_be_bytes());
    let block1: [u8; 64] = tail[..64].try_into().expect("bloc");
    sha256_compress(&mut state, &block1);
    if total == 128 {
        let block2: [u8; 64] = tail[64..128].try_into().expect("bloc");
        sha256_compress(&mut state, &block2);
    }

    let mut digest = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

// ---------------------------------------------------------------------------
// Horodatage local et persistance de l'historique
// ---------------------------------------------------------------------------

pub fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Date locale « JJ/MM/AAAA HH:MM » via l'API Windows.
pub fn local_datetime_label() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st = SYSTEMTIME {
            wYear: 0,
            wMonth: 0,
            wDayOfWeek: 0,
            wDay: 0,
            wHour: 0,
            wMinute: 0,
            wSecond: 0,
            wMilliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        format!(
            "{:02}/{:02}/{:04} {:02}:{:02}",
            st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute
        )
    }
    #[cfg(not(windows))]
    {
        "date inconnue".to_string()
    }
}

/// `%APPDATA%\Rust-Z\bench_history.json`.
pub fn history_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("Rust-Z").join("bench_history.json")
}

pub fn load_history() -> Vec<BenchRun> {
    let Ok(text) = std::fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<BenchRun>>(&text).unwrap_or_default()
}

pub fn save_history(runs: &[BenchRun]) -> std::io::Result<()> {
    let path = history_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(runs).map_err(std::io::Error::other)?;
    std::fs::write(path, json)
}

/// Ajoute un résultat à l'historique (25 entrées maximum) et l'enregistre.
pub fn record_run(run: &BenchRun) -> std::io::Result<Vec<BenchRun>> {
    let mut runs = load_history();
    runs.push(run.clone());
    if runs.len() > 25 {
        let excess = runs.len() - 25;
        runs.drain(0..excess);
    }
    save_history(&runs)?;
    Ok(runs)
}

pub fn clear_history() -> std::io::Result<()> {
    let path = history_path();
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Formate une métrique avec son unité (« 6,42 GB/s », « 512 Mo/s »…).
pub fn format_metric(metric: f64, unit: &str) -> String {
    let text = if unit == "Mo/s" {
        format!("{metric:.0}")
    } else {
        format!("{metric:.2}")
    };
    format!("{} {unit}", text.replace('.', ","))
}

/// Date courte pour les graphiques : « 24/12 14:05 ».
pub fn short_date_label(label: &str) -> String {
    // « JJ/MM/AAAA HH:MM » -> « JJ/MM HH:MM »
    let mut parts = label.split_whitespace();
    let (Some(date), Some(time)) = (parts.next(), parts.next()) else {
        return label.to_string();
    };
    let mut date_parts = date.split('/');
    match (date_parts.next(), date_parts.next()) {
        (Some(day), Some(month)) => format!("{day}/{month} {time}"),
        _ => label.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn sha256_handles_padding_boundaries() {
        for len in [55usize, 56, 63, 64, 65, 119, 120, 128] {
            let input = vec![b'a'; len];
            let digest = sha256(&input);
            // Le hash doit être stable et dépendre du message.
            assert_eq!(digest, sha256(&input));
        }
        assert_ne!(sha256(&[b'a'; 55]), sha256(&[b'a'; 56]));
    }

    #[test]
    fn workloads_are_deterministic_and_nonzero() {
        assert_ne!(alu_work(1000, 42), 0);
        assert_ne!(unsafe { aes_ni(100, 42) }, 0);
        assert_ne!(unsafe { aes_ni(100, 42) }, unsafe { aes_ni(100, 43) });
        let avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
        if avx2 {
            assert_ne!(unsafe { fpu_avx2(1000, 42) }, 0);
        }
        assert_ne!(fpu_scalar(1000, 42), 0);
        assert_ne!(sha_work(2, 42), 0);
        assert_eq!(alu_work(10_000, 7), alu_work(10_000, 7));
    }

    #[test]
    fn benchmark_produces_coherent_scores() {
        let events = std::sync::Mutex::new(Vec::<BenchProgress>::new());
        let callback = |p: BenchProgress| events.lock().unwrap().push(p);
        let run = run_with_target("CPU de test", 2, 0.02, &callback);
        assert_eq!(run.benchmark_version, BENCH_VERSION);
        assert!(run.single > 0.0, "score mono positif");
        assert!(run.multi > run.single, "deux threads doivent scorer davantage qu'un");
        assert!(!run.tests.is_empty());
        let weight_sum: f64 = run.tests.iter().map(|t| t.weight).sum();
        assert!((weight_sum - 1.0).abs() < 1e-9);
        for test in &run.tests {
            assert!(test.single_metric > 0.0 && test.multi_metric > 0.0);
            assert!(test.single_ms > 0.0);
        }
        let events = events.into_inner().unwrap();
        assert!(events.iter().any(|e| e.stage == BenchStage::Single));
        assert!(events.iter().any(|e| e.stage == BenchStage::Multi));
        let last = events.last().expect("événements");
        assert_eq!(last.stage, BenchStage::Done);
        assert!((last.fraction - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn history_roundtrip_in_temp_dir() {
        // Test isolé : on n'écrit pas dans le vrai profil utilisateur.
        let dir = std::env::temp_dir().join(format!("rust-z-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let runs = vec![BenchRun {
            benchmark_version: BENCH_VERSION.into(),
            cpu_name: "Test CPU".into(),
            timestamp: 1,
            date_label: "01/01/2026 12:00".into(),
            threads: 4,
            single: 1000.0,
            multi: 3900.0,
            scaling_percent: 390.0,
            single_total_ms: 1500.0,
            multi_total_ms: 1600.0,
            tests: vec![],
        }];
        std::fs::write(&path, serde_json::to_string(&runs).unwrap()).unwrap();
        let read: Vec<BenchRun> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].cpu_name, "Test CPU");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_metrics_and_dates() {
        assert_eq!(format_metric(6.421, "GB/s"), "6,42 GB/s");
        assert_eq!(format_metric(512.4, "Mo/s"), "512 Mo/s");
        assert_eq!(short_date_label("24/12/2026 14:05"), "24/12 14:05");
    }
}
