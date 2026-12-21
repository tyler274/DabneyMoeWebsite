//! Portfolio project groups rendered on the home page.
//!
//! Every `link.href` across all groups must be globally unique.

use super::{external, github, page, Project, ProjectGroup};

pub const PROJECTS: &[ProjectGroup] = &[
    ProjectGroup {
        title: "Elysian Realm OS Stack",
        projects: &[
            Project {
                name: "Elysian Realm",
                blurb: "Distribution CLI for building NixOS LiveUSBs, provisioning encrypted ZFS storage, running headless VM and hardware oracles, and publishing the 17-chapter OS book and companion papers.",
                tags: &["Rust", "NixOS", "ZFS", "Oracles"],
                links: &[
                    page("Architecture showcase", "/elysian"),
                    github("https://github.com/tyler274/elysian-realm"),
                    external("Public roadmap", "https://github.com/users/tyler274/projects/1"),
                ],
                icon: Some("/elysian/elysian-realm-emblem.png"),
            },
            Project {
                name: "Elysia Kernel",
                blurb: "Standalone Linux-compatible Rust kernel with PCIe/NVMe discovery, USB keyboard input, encrypted ZFS boot, KVM/SVM virtualization, and formal verification (archived predecessor: tyler274/moss-kernel).",
                tags: &["Rust", "Kernel", "NVMe", "ZFS"],
                links: &[
                    page("Workspace layout", "/elysian#kernel"),
                    github("https://github.com/tyler274/Elysia"),
                ],
                icon: Some("/elysian/elysia-kernel-emblem.png"),
            },
            Project {
                name: "PhiLia093 UEFI Bootloader",
                blurb: "Programmable UEFI bootloader for x86_64 and aarch64 derived from Edera Sprout (Apache-2.0), with read-only ZFS boot, graphical menu themes, and Secure Boot/TPM2 verification tests.",
                tags: &["Rust", "UEFI", "ZFS", "OVMF"],
                links: &[github("https://github.com/tyler274/PhiLia093")],
                icon: Some("/elysian/philia093-emblem.png"),
            },
            Project {
                name: "ElyLD Linker",
                blurb: "Incremental Rust ELF linker derived from Wild that patches outputs in place for fast rebuilds across Linux vmlinux, UEFI binaries, glibc DSOs, and NixOS stdenv with AAG/ATG complexity bounds.",
                tags: &["Rust", "ELF", "Linker", "NixOS"],
                links: &[github("https://github.com/tyler274/ElyLD")],
                icon: Some("/elysian/elyld-emblem.png"),
            },
            Project {
                name: "ElyMalloc Allocator",
                blurb: "Unified kernel and elysian-relibc allocator preserving the mimalloc v3 C interface in Rust with always-on MI_SECURE mitigations, Kani/Miri proofs, and AAG/ATG worst-case bounds.",
                tags: &["Rust", "C ABI", "Kani", "Miri"],
                links: &[github("https://github.com/tyler274/ElyMalloc")],
                icon: Some("/elysian/elymalloc-emblem.png"),
            },
            Project {
                name: "NixOS Workstation Configs",
                blurb: "Thin downstream consumer of inputs.elysian-realm managing host flake evaluations, personal workstation configuration, and reproducible system builds.",
                tags: &["NixOS", "Flakes", "OpenZFS"],
                links: &[github("https://github.com/tyler274/nixos")],
                icon: None,
            },
        ],
    },
    ProjectGroup {
        title: "Systems, Developer & Agent Tools",
        projects: &[
            Project {
                name: "HuntOS (Reignbow Arbiter)",
                blurb: "Track job applications and consulting leads locally. Hybrid keyword and vector search finds matches, and an agent-board integration shows planned work and progress.",
                tags: &["Rust", "Tauri", "SQLite", "MCP"],
                links: &[
                    page("Showcase", "/hunt-os"),
                    github("https://github.com/tyler274/hunt-os"),
                ],
                icon: Some("/hunt-os-crest.svg"),
            },
            Project {
                name: "Irontomb",
                blurb: "An offline project board for creating, searching and moving work items. The browser stores its board in IndexedDB. The desktop app and local MCP server share SQLite.",
                tags: &["Rust", "Leptos", "Tauri", "MCP"],
                links: &[github("https://github.com/tyler274/irontomb")],
                icon: None,
            },
            Project {
                name: "agent-board",
                blurb: "A Rust library and command-line tool for coordinating agents. A shared SQLite file stores messages and lets one agent at a time claim a resource.",
                tags: &["Rust", "SQLite", "MCP"],
                links: &[github("https://github.com/tyler274/agent-board")],
                icon: None,
            },
            Project {
                name: "agent-skills",
                blurb: "Reusable instructions for tracing work from Linear issues to commits and checking pull requests. Projects pin a revision so the workflow changes only when they update it.",
                tags: &["Linear", "GitHub", "Automation"],
                links: &[github("https://github.com/tyler274/agent-skills")],
                icon: None,
            },
            Project {
                name: "gssproxy",
                blurb: "My fork of gssproxy includes a Rust rewrite of the authentication proxy and its interposer. It calls the MIT Kerberos and GSSAPI C libraries through Rust bindings.",
                tags: &["Rust", "Kerberos", "GSSAPI"],
                links: &[github("https://github.com/tyler274/gssproxy")],
                icon: None,
            },
            Project {
                name: "Ungate",
                blurb: "In my fork of Ungate, I integrated Grok and Gemini support, updated the usage dashboard and added a stable tunnel option for the editor extension.",
                tags: &["TypeScript", "Editor extensions"],
                links: &[github("https://github.com/tyler274/ungate")],
                icon: None,
            },
        ],
    },
    ProjectGroup {
        title: "Health & Clinical Research",
        projects: &[
            Project {
                name: "Curie (Dabney.moe Clinical)",
                blurb: "Explore synthetic patient charts, cited answers, portable health records and diabetes and mental health tracking in a local-first clinical suite for web and Android.",
                tags: &["Rust", "Leptos", "Tauri", "FHIR"],
                links: &[external("Live demo", "/demo"), page("Overview", "/clinical")],
                icon: Some("/favicon.png"),
            },
            Project {
                name: "Recovery Care Finder",
                blurb: "Search U.S. mental health and addiction treatment facilities on your device. Filter by therapy, care setting and insurance, then share the filtered search by URL.",
                tags: &["Rust", "SAMHSA", "Local search"],
                links: &[page("Search facilities", "/tools/recovery")],
                icon: None,
            },
            Project {
                name: "Dux Ancestry & Genetics Workbench",
                blurb: "Explore ancestry, kinship and genetic markers from raw DNA or VCF files. The browser runs admixture models, PCA and chromosome painting without uploading the files.",
                tags: &["Rust", "Dioxus", "WebAssembly", "Genomics"],
                links: &[external("Open workbench", "/dux/")],
                icon: Some("/favicon.png"),
            },
        ],
    },
    ProjectGroup {
        title: "Creative & Media Tools",
        projects: &[
            Project {
                name: "Elysian Studio",
                blurb: "My Rust rewrite of Bambu Studio slices 3D models, previews toolpaths and controls printers over the local network. It supports CPU slicing and GPU contours with Vulkan or CUDA.",
                tags: &["Rust", "wgpu", "iced", "3D printing"],
                links: &[github("https://github.com/tyler274/elysian-studio")],
                icon: None,
            },
            Project {
                name: "VTuber Studio",
                blurb: "Animate Aha in the browser. The hair physics guide shows how the front locks rest on clothing and the rear strands settle as the head turns.",
                tags: &["Rust", "WebAssembly", "3D animation"],
                links: &[
                    page("Overview", "/vtuber"),
                    external("Open studio", "/vtuber/studio/"),
                    external(
                        "Hair physics guide",
                        "https://github.com/tyler274/DabneyMoeWebsite/blob/main/docs/vtuber-hair.md",
                    ),
                ],
                icon: None,
            },
            Project {
                name: "Voice Lab",
                blurb: "Listen to recorded dialogue pairs before revealing the speech engines. Compare time to first audio, playback gaps and voice similarity.",
                tags: &["Speech synthesis", "Blind listening"],
                links: &[
                    page("Compare voices", "/tools/voice-lab"),
                    github("https://github.com/tyler274/voice-lab"),
                ],
                icon: None,
            },
            Project {
                name: "Calibre Voicebox",
                blurb: "My Calibre plugin sends book passages to a local Voicebox server. Choose narrators, preview takes and attach a chaptered M4B audiobook to the original book.",
                tags: &["Calibre", "Python", "Audiobooks"],
                links: &[github("https://github.com/tyler274/calibre-voicebox")],
                icon: None,
            },
        ],
    },
];
