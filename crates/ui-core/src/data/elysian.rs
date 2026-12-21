//! Typed static data for the Elysian Realm OS stack showcase at `/elysian`.
//!
//! Zero em dashes (U+2014) and zero references to unrelated clinical products.

pub struct StackRepo {
    pub name: &'static str,
    pub slug: &'static str,
    pub url: &'static str,
    pub role: &'static str,
    pub attribution: &'static str,
    pub icon: Option<&'static str>,
    pub anchor: &'static str,
}

pub struct WorkspaceLayer {
    pub path: &'static str,
    pub role: &'static str,
    pub detail: &'static str,
}

pub struct HardwareTarget {
    pub codename: &'static str,
    pub model: &'static str,
    pub arch: &'static str,
    pub cpu: &'static str,
    pub gpu: &'static str,
    pub memory_storage: &'static str,
    pub io_wireless: &'static str,
    pub status: &'static str,
}

pub struct VerificationTier {
    pub tier: &'static str,
    pub title: &'static str,
    pub tools: &'static str,
    pub detail: &'static str,
}

pub struct PublicationHighlight {
    pub label: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
}

pub struct GovernanceItem {
    pub name: &'static str,
    pub detail: &'static str,
}

pub const ELYSIAN_REALM_GITHUB_URL: &str = "https://github.com/tyler274/elysian-realm";
pub const ELYSIAN_ROADMAP_URL: &str = "https://github.com/users/tyler274/projects/1";
pub const ELYSIAN_REALM_EMBLEM: &str = "/elysian/elysian-realm-emblem.png";

pub const STACK_REPOS: &[StackRepo] = &[
    StackRepo {
        name: "Elysian Realm",
        slug: "tyler274/elysian-realm",
        url: "https://github.com/tyler274/elysian-realm",
        role: "Distribution CLI, LiveUSB builder, ZFS provisioner, oracles, reference workstation profiles, 17-chapter book, and companion papers.",
        attribution: "MIT license (original workspace)",
        icon: Some("/elysian/elysian-realm-emblem.png"),
        anchor: "repositories",
    },
    StackRepo {
        name: "Elysia Kernel",
        slug: "tyler274/Elysia",
        url: "https://github.com/tyler274/Elysia",
        role: "Linux-compatible Rust kernel (117 modular crates across 8 domain groups, 110/117 = 94.0% forbid(unsafe_code), 72.1% LOC) with PCIe/NVMe, encrypted ZFS boot, KVM/SVM virtualization, and formal proofs (archived predecessor: tyler274/moss-kernel).",
        attribution: "Clean-room Rust kernel workspace",
        icon: Some("/elysian/elysia-kernel-emblem.png"),
        anchor: "kernel",
    },
    StackRepo {
        name: "PhiLia093 UEFI Bootloader",
        slug: "tyler274/PhiLia093",
        url: "https://github.com/tyler274/PhiLia093",
        role: "Programmable UEFI bootloader for x86_64 and aarch64 with read-only ZFS boot, graphical menu themes, and Secure Boot/TPM2 policy checks.",
        attribution: "Derived from Edera Sprout (Apache-2.0)",
        icon: Some("/elysian/philia093-emblem.png"),
        anchor: "repositories",
    },
    StackRepo {
        name: "ElyLD Linker",
        slug: "tyler274/ElyLD",
        url: "https://github.com/tyler274/ElyLD",
        role: "Incremental Rust ELF linker targeting kernel vmlinux, UEFI binaries, glibc DSOs, and NixOS stdenv with AAG/ATG complexity bounds.",
        attribution: "Derived from Wild (MIT/Apache-2.0)",
        icon: Some("/elysian/elyld-emblem.png"),
        anchor: "repositories",
    },
    StackRepo {
        name: "ElyMalloc Allocator",
        slug: "tyler274/ElyMalloc",
        url: "https://github.com/tyler274/ElyMalloc",
        role: "Unified kernel and elysian-relibc allocator preserving the mimalloc v3 C ABI with always-on MI_SECURE mitigations, Kani/Miri proofs, and AAG/ATG bounds.",
        attribution: "Derived from Microsoft mimalloc v3 (MIT)",
        icon: Some("/elysian/elymalloc-emblem.png"),
        anchor: "repositories",
    },
    StackRepo {
        name: "NixOS Workstation Configs",
        slug: "tyler274/nixos",
        url: "https://github.com/tyler274/nixos",
        role: "Thin downstream consumer of inputs.elysian-realm driving host flake evaluations, personal machine configuration, and reproducible system builds.",
        attribution: "Consumes elysian-realm modules via flake input",
        icon: None,
        anchor: "repositories",
    },
];

pub const WORKSPACE_LAYERS: &[WorkspaceLayer] = &[
    WorkspaceLayer {
        path: "kernel/",
        role: "Core Kernel Entry & Syscall Dispatch",
        detail: "Architecture bring-up (x86_64 and aarch64), boot handoff from PhiLia093, trap/syscall ABI, and strict TCB isolation.",
    },
    WorkspaceLayer {
        path: "crates/{core,sched,fs,zfs}/",
        role: "Scheduling, VFS & Native Encrypted ZFS",
        detail: "Pure-safe Rust domain crates for asymmetric Zen 5/hybrid scheduling, VFS/tmpfs/overlay, and native ZFS pool/dataset/keystore support.",
    },
    WorkspaceLayer {
        path: "crates/{net,drivers,security,virt}/",
        role: "Networking, Hardware Drivers, Security & VMM",
        detail: "TCP/IP and WireGuard stack, PCIe/NVMe/xHCI/audio/GPU drivers, capability and lockdown policies, and KVM/SVM nested virtualization.",
    },
    WorkspaceLayer {
        path: "tools/ & formal/",
        role: "Audits, Ratchets & Formal Proofs",
        detail: "Verus (417 proof fns across 65 files), Kani (726 harnesses), Loom DPOR (57 tests), Miri Tree Borrows (1,513 tests + 24 doctests), and Lean 4 placement proofs.",
    },
];

pub const HARDWARE_TARGETS: &[HardwareTarget] = &[
    HardwareTarget {
        codename: "Cyrene",
        model: "Desktop Reference Workstation (X870E)",
        arch: "x86_64",
        cpu: "AMD Ryzen 9 9950X3D (dual-CCD Zen 5, 3D V-Cache)",
        gpu: "NVIDIA RTX 5090 (open-gpu-kernel / GSP-RM)",
        memory_storage: "Dual NVMe ZFS mirror, encrypted root datasets",
        io_wireless: "Realtek RTL8126 5GbE, USB4/xHCI, PCIe Gen 5",
        status: "Primary reference profile; bare-metal bring-up gated",
    },
    HardwareTarget {
        codename: "ThinkPad P16 Gen 2",
        model: "Lenovo 21FA002TUS Mobile Workstation",
        arch: "x86_64",
        cpu: "Intel Core i7-13700HX (8P+8E, 24T, HWP/ITMT/HFI)",
        gpu: "Hybrid Intel UHD + NVIDIA RTX 2000 Ada Laptop (8 GB GDDR6)",
        memory_storage: "32 GB DDR5-5600 (4 slots), dual M.2 PCIe 4.0 NVMe Opal2",
        io_wireless: "Intel Wi-Fi 6E AX211 + BT 5.3, 2x Thunderbolt 4, SD Express 7.0",
        status: "Reference profile and 8-gate read-only oracle",
    },
    HardwareTarget {
        codename: "Surface Pro 11",
        model: "Microsoft Surface Pro 11th Edition (X1E80100, denali-oled)",
        arch: "aarch64",
        cpu: "Qualcomm Snapdragon X Elite (12-core Oryon, 3x4 clusters, EL2)",
        gpu: "Adreno X1-85 (drm-msm + Turnip/Vulkan) + Hexagon NPU",
        memory_storage: "PCIe Gen 4 M.2 2230 NVMe, DT/OFW + PhiLia093 UEFI",
        io_wireless: "FastConnect 7800 Wi-Fi 7 (ath12k) + BT 5.4, dual USB4/PD, SAM",
        status: "Reference profile and ARM64 hardware oracle",
    },
];

pub const VERIFICATION_TIERS: &[VerificationTier] = &[
    VerificationTier {
        tier: "Tier 0",
        title: "Fast Static & Unit Gates",
        tools: "cargo fmt, clippy -D warnings, cargo test, py_compile, unittest",
        detail: "Runs on every commit and PR across host targets, dual-arch no_std builds, and stdlib-only Python oracle suites.",
    },
    VerificationTier {
        tier: "Tier 1",
        title: "Headless VM & Hardware Oracles",
        tools: "Firecracker, QEMU q35, OVMF Secure Boot, swtpm TPM2, ZTS",
        detail: "Exercises LiveUSB provisioning, dual-NVMe ZFS mirror reboot, nested SVM/VMX launch, EAC readiness, libc differential parity, and isolation audits.",
    },
    VerificationTier {
        tier: "Tier 2",
        title: "Formal Proofs & AAG/ATG Bounds",
        tools: "Verus, Kani (CBMC), Loom DPOR, Miri Tree Borrows, Lean 4",
        detail: "417 Verus SMT proof functions (65 files), 726 Kani CBMC harnesses, 57 Loom DPOR tests, 1,513 Miri Tree Borrows tests (+24 doctests), 94.0% forbid(unsafe_code) crates (110/117), 72.1% LOC share, plus Lean 4 AAG/ATG bounds for ElyMalloc and ElyLD.",
    },
];

pub const PUBLICATIONS: &[PublicationHighlight] = &[
    PublicationHighlight {
        label: "Book (17 Chapters)",
        title: "The Design and Implementation of the Elysian Realm Operating System - As I've Written",
        detail: "By Tyler Port. Covers boot architecture, native encrypted ZFS, asymmetric scheduling, sovereign networking, GPU/DMA-BUF pipelines, rootless OCI, and formal verification with offline citation tooltips and Appendix A crate maps.",
    },
    PublicationHighlight {
        label: "White Papers P1-P8",
        title: "arXiv-Safe Companion Technical Papers",
        detail: "Eight deterministic LaTeX papers with verified quantitative tables, balanced cross-references, zero shell-escape or \\write18 macros, and DOI-backed citation records.",
    },
];

pub const GOVERNANCE_ITEMS: &[GovernanceItem] = &[
    GovernanceItem {
        name: "Public Roadmap",
        detail: "Tracked openly on GitHub Project V2 #1 across Stage 1 through Stage 4 bring-up, multi-device profiles, and release engineering.",
    },
    GovernanceItem {
        name: "DCO 1.1 Sign-Off",
        detail: "Every commit across all five stack repositories carries a Signed-off-by trailer verified by CI workflow and local commit-msg hook.",
    },
    GovernanceItem {
        name: "SemVer 2.0.0 & Release Checks",
        detail: "Automated semver-check workflows validate version bumps, crate packaging, and broken-link-free RustDoc generation.",
    },
    GovernanceItem {
        name: "crates.io OIDC Trusted Publishing",
        detail: "SHA-pinned release-publish workflows target dedicated crates-io environments with dry-run defaults and least-privilege permissions.",
    },
];

pub fn assert_no_em_dash(text: &str, context: &str) {
    assert!(
        !text.contains('\u{2014}'),
        "em dash (U+2014) is forbidden in {context}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elysian_data_has_zero_em_dashes_and_zero_clinical_refs() {
        for r in STACK_REPOS {
            for s in [r.name, r.slug, r.url, r.role, r.attribution, r.anchor] {
                assert_no_em_dash(s, r.name);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
            if let Some(icon) = r.icon {
                assert!(icon.starts_with("/elysian/"));
            }
        }
        for w in WORKSPACE_LAYERS {
            for s in [w.path, w.role, w.detail] {
                assert_no_em_dash(s, w.path);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
        }
        for h in HARDWARE_TARGETS {
            for s in [
                h.codename,
                h.model,
                h.arch,
                h.cpu,
                h.gpu,
                h.memory_storage,
                h.io_wireless,
                h.status,
            ] {
                assert_no_em_dash(s, h.codename);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
        }
        for v in VERIFICATION_TIERS {
            for s in [v.tier, v.title, v.tools, v.detail] {
                assert_no_em_dash(s, v.tier);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
        }
        for p in PUBLICATIONS {
            for s in [p.label, p.title, p.detail] {
                assert_no_em_dash(s, p.label);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
        }
        for g in GOVERNANCE_ITEMS {
            for s in [g.name, g.detail] {
                assert_no_em_dash(s, g.name);
                assert!(!s.to_ascii_lowercase().contains("curie"));
            }
        }
    }
}
