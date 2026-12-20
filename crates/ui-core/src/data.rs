//! Static content for the site, sourced from Tyler Port's resume.
//! Keeping it here means the web (SSR) and Tauri (CSR) builds render
//! identical copy from a single source of truth.

pub struct Service {
    pub title: &'static str,
    pub blurb: &'static str,
    pub icon: &'static str,
}

pub struct Role {
    pub company: &'static str,
    pub location: &'static str,
    pub title: &'static str,
    pub period: &'static str,
    pub points: &'static [&'static str],
}

pub struct SkillGroup {
    pub label: &'static str,
    pub items: &'static [&'static str],
}

pub struct Expertise {
    pub title: &'static str,
    pub blurb: &'static str,
    pub image: &'static str,
    pub image_alt: &'static str,
}

pub struct Project {
    pub name: &'static str,
    pub blurb: &'static str,
    pub tags: &'static [&'static str],
    pub href: &'static str,
    pub demo_href: Option<&'static str>,
    pub icon: Option<&'static str>,
}

pub const PROFILE_PHOTO: &str = "/photos/tyler-dunes.jpg";
pub const ABOUT_PHOTO: &str = "/photos/tyler-travel.png";

pub const TAGLINE: &str = "Rust systems engineer · GPU computing · Founding engineer";

pub const SUMMARY: &str = "I work on the code that boots a machine, discovers its devices, \
links its programs, and allocates their memory. I build Rust libraries that C programs can \
call and use formal verification to check allocator arithmetic and wire formats. As a founding \
engineer, I built Coda Health's clinical MVP in under two months and launched voice agent \
pilots at two U.S. clinical networks with Tivara.";

pub const ABOUT: &str = "When I'm not shipping systems code, you'll find me behind a camera \
or exploring somewhere new. I bring the same curiosity I have for travel and culture to \
every engineering problem-whether that's parallelizing orbital mechanics at JPL, teaching \
GPU programming at Caltech, or building the next thing from scratch.";

pub const EXPERTISE: &[Expertise] = &[
    Expertise {
        title: "NVIDIA CUDA & GPU Programming",
        blurb:
            "From lecturing for CS179 at Caltech to CUDA C++ at JPL and Zeiss, I design and ship \
                parallel algorithms on GPUs-scientific simulation, ML inference, and \
                real-time image pipelines.",
        image: "/photos/gpu-compute.jpg",
        image_alt: "Isometric illustration of a parallel GPU compute die with glowing cyan and emerald streaming cores",
    },
    Expertise {
        title: "FPGAs & Hardware Acceleration",
        blurb: "At Carl Zeiss I deployed PyTorch models on AMD/Xilinx FPGAs for real-time \
                image signal processing. Comfortable from board bring-up through SYCL, \
                VHDL, and the full HPC stack.",
        image: "/photos/fpga-silicon.jpg",
        image_alt: "Overhead illustration of an FPGA silicon die showing programmable logic arrays and routing fabric",
    },
];

pub const SERVICES: &[Service] = &[
    Service {
        title: "Rust & Systems Engineering",
        blurb: "Memory-safe, high-throughput systems software, services, and tooling built \
                in Rust, C, and C++, from low-level runtimes to production backends.",
        icon: "⚙",
    },
    Service {
        title: "GPU & HPC Acceleration",
        blurb: "CUDA, SYCL, OpenCL, and HIP work that turns slow numerical pipelines into \
                parallel ones. Experience accelerating scientific and ML workloads on GPUs \
                and FPGAs.",
        icon: "▲",
    },
    Service {
        title: "Full-Stack & Product",
        blurb: "End-to-end delivery in TypeScript, React, Node.js, and Rust/Leptos, \
                including the infrastructure, CI, and ops needed to ship and keep it running.",
        icon: "◆",
    },
    Service {
        title: "DevOps & Infrastructure",
        blurb: "Docker, Linux, CI/CD, and monitoring for teams that need reliable \
                infrastructure without a dedicated platform org.",
        icon: "❖",
    },
];

pub const PROJECTS: &[Project] = &[
    Project {
        name: "moss kernel",
        blurb: "In my fork of this Linux-compatible Rust kernel, I added device discovery \
                behind nested PCIe switches, support for multiple NVMe controllers, and \
                USB input decoding. My focus is x86-64 workstation bring-up.",
        tags: &["Rust", "Kernel development", "PCIe", "NVMe", "USB"],
        href: "https://github.com/tyler274/moss-kernel",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "Sprout UEFI bootloader",
        blurb: "I extended Edera's Sprout bootloader with a read-only ZFS reader from moss. \
                The first stage starts on the FAT32 EFI system partition and can read ZFS \
                before the kernel starts.",
        tags: &["Rust", "UEFI", "ZFS", "Bootloaders"],
        href: "https://github.com/tyler274/sprout",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "NixOS live USB and installer",
        blurb: "I built a hybrid UEFI image with a moss demo and a declarative ZFS installer. \
                Automated checks boot the image with QEMU and OVMF and exercise the installer \
                against virtual disks.",
        tags: &["NixOS", "QEMU", "OVMF", "ZFS"],
        href: "https://github.com/tyler274/nixos",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "ElyLD",
        blurb: "My fork of the Wild ELF linker can link the x86-64 Linux kernel and glibc \
                for a bootable system. A QEMU test boots the kernel and checks that init \
                runs. Incremental links patch the existing binary in place.",
        tags: &["Rust", "ELF", "Linux kernel", "glibc", "QEMU"],
        href: "https://github.com/tyler274/ElyLD",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "ElyMalloc",
        blurb: "My Rust allocator exposes the mimalloc v3 C ABI to C callers. It's been \
                stable as the primary system allocator on my own devices since September 2026. \
                I used Kani for bounded checks of size classes and padding arithmetic.",
        tags: &["Rust", "C ABI", "mimalloc", "NixOS", "Kani"],
        href: "https://github.com/tyler274/ElyMalloc",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "gssproxy",
        blurb: "My Rust rewrite calls the MIT Kerberos and GSSAPI C libraries through a \
                foreign function interface (FFI). For the XDR/gssx codec, I used Kani \
                to check round trips and panic-free decoding of bounded byte strings.",
        tags: &["Rust", "C", "FFI", "Kerberos", "Formal verification"],
        href: "https://github.com/tyler274/gssproxy",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "Irontomb",
        blurb: "A local-first project board for the browser and desktop. I built atomic \
                saves in IndexedDB, SQLite storage for desktop, and portable backups so \
                a workspace can move between them. An MCP server lets agents update issues.",
        tags: &[
            "Rust",
            "Leptos",
            "WebAssembly",
            "Tauri",
            "IndexedDB",
            "SQLite",
        ],
        href: "https://github.com/tyler274/irontomb",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "agent-board",
        blurb: "A Rust library, CLI, and MCP server for agents sharing a workspace. \
                Agents leave messages in durable inboxes and claim resources with atomic \
                leases. One local SQLite file holds the state between runs.",
        tags: &["Rust", "SQLite", "Concurrency", "MCP", "CLI"],
        href: "https://github.com/tyler274/agent-board",
        demo_href: None,
        icon: None,
    },
    Project {
        name: "Curie (Dabney.moe Clinical)",
        blurb: "Clean-room local-first Rust, WebAssembly, and native Android (APK/F-Droid) \
                clinical suite built on Dabney.moe: medical portal sign-in (SMART on FHIR), \
                tamper-verified SHA-256 Portable Health Passports, automated HIPAA records \
                release, 42 CFR Part 2 isolation, Physician Non-BAA Safe Mode, grounded AI \
                chat with verbatim citations, 3D diabetes/CGM & guided mental health panels \
                with default-linked tracking, and 9 languages + Semitic RTL.",
        tags: &[
            "Rust",
            "Leptos",
            "Tauri / Android",
            "WebAssembly",
            "FHIR",
            "Agent Harness",
        ],
        href: "https://dabney.moe/demo",
        demo_href: Some("/demo"),
        icon: Some("/favicon.png"),
    },
    Project {
        name: "Dux Ancestry & Genetics Workbench",
        blurb: "Browser-only Rust & WebAssembly population genetics and personal genomics \
                workbench hosted at dabney.moe/dux/: distance & NNLS admixture modeling, PCA, \
                2D/3D coordinate views, multi-provider raw DNA & VCF parsing, pharmacogenomic \
                and clinical marker calling, polygenic risk scoring, ROH & KING kinship/IBD, \
                formal f3/f4/qpWave/qpAdm, Hudson Fst, and diploid HMM chromosome painting \
                with zero server uploads.",
        tags: &["Rust", "Dioxus", "WASM", "Web Workers", "Genomics"],
        href: "https://dabney.moe/dux/",
        demo_href: Some("/dux/"),
        icon: Some("/favicon.png"),
    },
    Project {
        name: "HuntOS (Reignbow Arbiter)",
        blurb: "Local-first cross-platform Rust and Google Antigravity SDK operating system for \
                technical job hunts and B2B consulting (W-2 + Dabney.moe SOW CRM): typed \
                SeaORM 2.0 SQLite persistence, reusable wasm32 hybrid BM25 + dense vector RRF \
                search (crates/hunt-search), hunt-mcp stdio MCP server with RecruiterLock and \
                rolling cap safety guardrails, multi-ATS discovery & 1-page resume pipeline, \
                and a zero-PII client-side WebCrypto AES-256-GCM vault for static publishing.",
        tags: &[
            "Rust",
            "Tauri v2 / WASM",
            "Antigravity SDK",
            "MCP",
            "SeaORM",
            "Hybrid Search",
            "WebCrypto",
        ],
        href: "https://github.com/tyler274/hunt-os",
        demo_href: Some("/hunt-os"),
        icon: Some("/hunt-os-crest.svg"),
    },
    Project {
        name: "Elysian Studio",
        blurb: "Safe-Rust rewrite of Bambu Studio. Deterministic CPU slicing (walls, infill, \
                supports), wgpu Vulkan compute contours, an iced UI, and LAN MQTT/FTPS \
                printer control. Uses ElyMalloc in-process and links with ElyLD.",
        tags: &["Rust", "wgpu", "Vulkan", "iced", "3D printing"],
        href: "https://github.com/tyler274/elysian-studio",
        demo_href: None,
        icon: None,
    },
];

pub const EXPERIENCE: &[Role] = &[
    Role {
        company: "Coda Health",
        location: "Remote",
        title: "Founding Senior Software Engineer",
        period: "October 2026 – November 2026",
        points: &[
            "Built the clinical MVP in under two months. I connected clinician and patient \
             apps to Rust and Axum services, multi-tenant PostgreSQL, real-time event streams, \
             Apple Health, and Android Health Connect.",
            "Modeled care workflow synchronization in TLA+. Tested the implementation \
             with PostgreSQL crash recovery scenarios, Android emulators, and browser automation.",
            "Built a tool-calling AI assistant with local semantic search, medical document \
             extraction, and health portal integrations.",
            "Automated reproducible Nix containers, Google Cloud infrastructure in OpenTofu \
             (Cloud Run, Kubernetes, Cloud SQL, secrets management), OpenTelemetry and \
             Datadog observability, and Firecracker-sandboxed CI.",
        ],
    },
    Role {
        company: "Tivara",
        location: "New York City",
        title: "Founding Software Engineer",
        period: "May 2025 – Aug 2025",
        points: &[
            "Launched voice agent pilots for patient intake and scheduling at two U.S. clinical networks.",
            "Built the clinician interface in React and TypeScript, wrote the Node.js APIs, \
             and operated the pilot infrastructure.",
        ],
    },
    Role {
        company: "Freelance Engineer & Independent Game Developer",
        location: "Remote",
        title: "Independent Contractor",
        period: "Oct 2024 – Present",
        points: &[
            "Extended the moss kernel and Sprout bootloader in Rust. Built NixOS image \
             tests with QEMU and added incremental ELF linking to ElyLD.",
            "Built Irontomb for local project tracking and agent-board for coordination \
             between agents. Both expose MCP tools backed by SQLite.",
            "Built custom software for clients leveraging Rust, Python, C++, and GPU \
             acceleration, and designed the core systems for the independent game Rummage.",
        ],
    },
    Role {
        company: "Dabney.moe",
        location: "Side Project",
        title: "Creator & Maintainer",
        period: "2016 – Present",
        points: &[
            "Long-running personal engineering platform since 2016, evolved into a single \
             Rust UI crate targeting Web (Leptos SSR + WebAssembly), Desktop, and native \
             Android (Tauri v2), shipped via a Nix-driven multi-cloud (GCP/AWS/Azure) \
             Terraform CI/CD pipeline producing hardened static containers.",
            "Built Curie from November 2026: a zero-PHI local-first clinical suite \
             with tamper-verified Portable Health Passports, standalone Diabetes/3D CGM and \
             guided Mental Health panels with default-linked tracking, 42 CFR Part 2 \
             isolation, Physician Non-BAA Safe Mode + Executed HIPAA BAA gating, 9 languages \
             with Semitic RTL, native Android APK/F-Droid app (Health Connect & Keystore \
             vault), and an interactive /demo investor showcase with cited GCP + Gemini \
             unit-economics modeling.",
            "Also hosts Dux, a browser-only Rust & WebAssembly population genetics and \
             personal genomics workbench with zero server uploads.",
        ],
    },
    Role {
        company: "Carl Zeiss AG",
        location: "Germany",
        title: "System Software Engineer",
        period: "Mar 2023 – Mar 2024",
        points: &[
            "Led systems engineering for high-performance computing on GPUs and FPGAs, \
             specializing in CUDA C++, SYCL, and Python to accelerate scientific and AI/ML \
             workloads.",
            "Managed master's students and interns on GPU/FPGA programming and system \
             optimization projects.",
            "Built and deployed FPGA implementations of PyTorch models for real-time image \
             signal processing pipelines.",
        ],
    },
    Role {
        company: "Caltech",
        location: "Pasadena, CA",
        title: "Lecturer & Teaching Assistant, Computer Science",
        period: "Apr 2018 – Jun 2022",
        points: &[
            "Taught and developed course material for CS179 (GPU Programming), covering \
             NVIDIA CUDA for parallel algorithms.",
            "Taught Rust for the CS11 workshop and ported CS24 (Operating Systems) \
             assignments from C to Rust.",
            "Taught relational database theory and SQL application development in CS121.",
        ],
    },
    Role {
        company: "NASA Jet Propulsion Laboratory",
        location: "Pasadena, CA",
        title: "Software Engineering Intern",
        period: "Jan 2018 – Jun 2018",
        points: &[
            "Accelerated Europa Lander orbital calculations by reimplementing MATLAB in \
             CUDA C++ for large-scale parallel simulation and visualization.",
        ],
    },
    Role {
        company: "Tinder Inc.",
        location: "Los Angeles, CA",
        title: "Software Engineering Intern",
        period: "Jun 2018 – Aug 2018",
        points: &[
            "Built a Prometheus/Grafana extension (Python, Puppet) to trace microservice \
             dependencies and pinpoint root causes of service degradation.",
        ],
    },
    Role {
        company: "Caltech IMSS / UGCS",
        location: "Pasadena, CA",
        title: "IMSS Representative & Systems Administrator",
        period: "Jan 2016 – Jun 2022",
        points: &[
            "Administered a 150 TB storage array and compute resources, keeping them highly \
             available for thousands of users in a Linux environment.",
        ],
    },
];

pub const SKILLS: &[SkillGroup] = &[
    SkillGroup {
        label: "Languages",
        items: &[
            "Rust",
            "Python",
            "C / C++",
            "CUDA / SYCL / OpenCL / HIP",
            "SQL",
            "Swift",
            "C#",
            "Java / Kotlin",
            "TypeScript / JavaScript",
            "Haskell",
            "OCaml",
            "VHDL",
        ],
    },
    SkillGroup {
        label: "Platforms & Tech",
        items: &[
            "Linux (Gentoo, Arch, RHEL, Debian)",
            "Dioxus",
            "PostgreSQL / pgvector",
            "Valkey / Redis",
            "HPC environments",
            "FPGAs (Intel, AMD)",
            "Docker",
            "Nix",
            "Terraform / OpenTofu",
            "CI/CD (GitHub Actions)",
            "Cloud (GCP, AWS, Azure)",
            "Git",
            "Windows",
            "macOS",
            "BSD",
        ],
    },
    SkillGroup {
        label: "Specialties",
        items: &[
            "GPU computing & parallelization",
            "Systems engineering & administration",
            "DevOps & infrastructure",
            "High-performance computing",
            "Cross-platform apps (Dioxus, Tauri, Leptos/WASM)",
            "Kernel development (PCIe, NVMe, USB)",
            "UEFI boot and ZFS storage",
            "Virtualization (QEMU, Firecracker)",
            "Local-first storage (SQLite, IndexedDB)",
            "Agent coordination (MCP, resource leases)",
            "Formal verification (TLA+, Kani)",
            "OpenTelemetry / Datadog",
            "Memory allocators",
            "ELF linkers",
            "AI/ML (PyTorch)",
            "Low-level programming",
            "Relational database design",
            "Computer graphics",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taglines_are_present() {
        assert!(!TAGLINE.trim().is_empty(), "TAGLINE must not be empty");
        assert!(!SUMMARY.trim().is_empty(), "SUMMARY must not be empty");
    }

    #[test]
    fn services_are_well_formed() {
        assert!(!SERVICES.is_empty(), "expected at least one service");
        for s in SERVICES {
            assert!(
                !s.title.trim().is_empty(),
                "service title must not be empty"
            );
            assert!(
                !s.blurb.trim().is_empty(),
                "service blurb must not be empty: {}",
                s.title
            );
            assert!(
                !s.icon.trim().is_empty(),
                "service icon must not be empty: {}",
                s.title
            );
        }
    }

    #[test]
    fn projects_are_well_formed() {
        assert!(!PROJECTS.is_empty(), "expected at least one project");
        for p in PROJECTS {
            assert!(!p.name.trim().is_empty(), "project name must not be empty");
            assert!(
                !p.blurb.trim().is_empty(),
                "project blurb must not be empty: {}",
                p.name
            );
            assert!(
                p.href.starts_with("https://"),
                "project href must be https: {}",
                p.name
            );
            if let Some(demo) = p.demo_href {
                assert!(
                    demo.starts_with('/') || demo.starts_with("https://"),
                    "project demo_href must be root-relative or https: {}",
                    p.name
                );
            }
            assert!(!p.tags.is_empty(), "project must have tags: {}", p.name);
            for tag in p.tags {
                assert!(
                    !tag.trim().is_empty(),
                    "project tag must not be empty: {}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn experience_is_well_formed() {
        assert!(!EXPERIENCE.is_empty(), "expected at least one role");
        for r in EXPERIENCE {
            assert!(
                !r.company.trim().is_empty(),
                "role company must not be empty"
            );
            assert!(
                !r.location.trim().is_empty(),
                "role location must not be empty: {}",
                r.company
            );
            assert!(
                !r.title.trim().is_empty(),
                "role title must not be empty: {}",
                r.company
            );
            assert!(
                !r.period.trim().is_empty(),
                "role period must not be empty: {}",
                r.company
            );
            assert!(
                !r.points.is_empty(),
                "role must have at least one bullet point: {}",
                r.company
            );
            for p in r.points {
                assert!(
                    !p.trim().is_empty(),
                    "role bullet must not be empty: {}",
                    r.company
                );
            }
        }
    }

    #[test]
    fn expertise_is_well_formed() {
        assert!(
            !EXPERTISE.is_empty(),
            "expected at least one expertise area"
        );
        for e in EXPERTISE {
            assert!(
                !e.title.trim().is_empty(),
                "expertise title must not be empty"
            );
            assert!(
                !e.blurb.trim().is_empty(),
                "expertise blurb must not be empty: {}",
                e.title
            );
            assert!(
                !e.image.trim().is_empty(),
                "expertise image must not be empty: {}",
                e.title
            );
            assert!(
                !e.image_alt.trim().is_empty(),
                "expertise image alt must not be empty: {}",
                e.title
            );
        }
    }

    #[test]
    fn about_copy_is_present() {
        assert!(!ABOUT.trim().is_empty(), "ABOUT must not be empty");
    }

    #[test]
    fn skills_are_well_formed() {
        assert!(!SKILLS.is_empty(), "expected at least one skill group");
        for g in SKILLS {
            assert!(
                !g.label.trim().is_empty(),
                "skill group label must not be empty"
            );
            assert!(
                !g.items.is_empty(),
                "skill group must have items: {}",
                g.label
            );
            for item in g.items {
                assert!(
                    !item.trim().is_empty(),
                    "skill item must not be empty: {}",
                    g.label
                );
            }
        }
    }
}
