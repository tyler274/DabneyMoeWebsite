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

pub struct ProjectGroup {
    pub title: &'static str,
    pub projects: &'static [Project],
}

pub struct Project {
    pub name: &'static str,
    pub blurb: &'static str,
    pub tags: &'static [&'static str],
    pub links: &'static [ProjectLink],
    pub icon: Option<&'static str>,
}

pub struct ProjectLink {
    pub label: &'static str,
    pub href: &'static str,
    /// Standalone apps and off-site pages need full navigation, not the Leptos router.
    pub external: bool,
}

const fn page(label: &'static str, href: &'static str) -> ProjectLink {
    ProjectLink {
        label,
        href,
        external: false,
    }
}

const fn external(label: &'static str, href: &'static str) -> ProjectLink {
    ProjectLink {
        label,
        href,
        external: true,
    }
}

const fn github(href: &'static str) -> ProjectLink {
    external("GitHub", href)
}

pub const PROFILE_PHOTO: &str = "/photos/tyler-dunes.jpg";
pub const ABOUT_PHOTO: &str = "/photos/tyler-travel.png";

pub const TAGLINE: &str = "Independent software engineer & freelance contractor";

pub const SUMMARY: &str = "Caltech-trained software engineer specializing in Rust, GPU \
computing, and high-performance systems. Previously Coda Health's Founding Senior \
Software Engineer (Oct–Nov 2026), where I built their platform to MVP before focusing on \
my own vision, including my long-running Dabney.moe side project (2016–Present) and its \
Curie local-first Rust clinical suite, HuntOS, plus Elysian Studio, ElyMalloc, and ElyLD \
in safe Rust. I take projects from first commit to production deployment and am available \
for freelance and contract work.";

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

pub const PROJECTS: &[ProjectGroup] = &[
    ProjectGroup {
        title: "Creative tools",
        projects: &[
            Project {
                name: "VTuber Studio",
                blurb: "Animate Aha in the browser. The hair physics guide shows how the front locks rest on clothing and the rear strands settle as the head turns.",
                tags: &["Rust", "WebAssembly", "3D animation"],
                links: &[
                    page("Overview", "/vtuber"),
                    external("Open studio", "/vtuber/studio/"),
                    external("Hair physics guide", "https://github.com/tyler274/DabneyMoeWebsite/blob/main/docs/vtuber-hair.md"),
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
            Project {
                name: "Elysian Studio",
                blurb: "My Rust rewrite of Bambu Studio slices 3D models, previews toolpaths and controls printers over the local network. It supports CPU slicing and GPU contours with Vulkan or CUDA.",
                tags: &["Rust", "wgpu", "iced", "3D printing"],
                links: &[github("https://github.com/tyler274/elysian-studio")],
                icon: None,
            },
        ],
    },
    ProjectGroup {
        title: "Health and research",
        projects: &[
            Project {
                name: "Recovery Care Finder",
                blurb: "Search U.S. mental health and addiction treatment facilities on your device. Filter by therapy, care setting and insurance, then share the filtered search by URL.",
                tags: &["Rust", "SAMHSA", "Local search"],
                links: &[page("Search facilities", "/tools/recovery")],
                icon: None,
            },
            Project {
                name: "Curie (Dabney.moe Clinical)",
                blurb: "Explore synthetic patient charts, cited answers, portable health records and diabetes and mental health tracking in a local-first clinical suite for web and Android.",
                tags: &["Rust", "Leptos", "Tauri", "FHIR"],
                links: &[external("Live demo", "/demo"), page("Overview", "/clinical")],
                icon: Some("/favicon.png"),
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
        title: "Work and developer tools",
        projects: &[
            Project {
                name: "HuntOS (Reignbow Arbiter)",
                blurb: "Track job applications and consulting leads locally. Hybrid keyword and vector search finds matches, and an agent-board integration shows planned work and progress.",
                tags: &["Rust", "Tauri", "SQLite", "MCP"],
                links: &[page("Showcase", "/hunt-os"), github("https://github.com/tyler274/hunt-os")],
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
                name: "Ungate",
                blurb: "In my fork of Ungate, I integrated Grok and Gemini support, updated the usage dashboard and added a stable tunnel option for the editor extension.",
                tags: &["TypeScript", "Editor extensions"],
                links: &[github("https://github.com/tyler274/ungate")],
                icon: None,
            },
        ],
    },
    ProjectGroup {
        title: "Operating systems and runtimes",
        projects: &[
            Project {
                name: "Elysian Realm",
                blurb: "A Rust command-line tool for building a NixOS live USB, provisioning ZFS storage and installing the system. It prints a plan by default before writing to disk.",
                tags: &["Rust", "NixOS", "ZFS"],
                links: &[github("https://github.com/tyler274/elysian-realm")],
                icon: None,
            },
            Project {
                name: "NixOS hardware and storage tests",
                blurb: "My NixOS configuration packages Elysian Realm and includes a QEMU boot test for moss and a harness for running OpenZFS compatibility tests.",
                tags: &["NixOS", "QEMU", "OpenZFS"],
                links: &[github("https://github.com/tyler274/nixos")],
                icon: None,
            },
            Project {
                name: "moss kernel",
                blurb: "In my fork of this Linux-compatible Rust kernel, I added PCIe device discovery, USB keyboard input and support for booting from encrypted ZFS storage on NVMe.",
                tags: &["Rust", "PCIe", "NVMe", "ZFS"],
                links: &[github("https://github.com/tyler274/moss-kernel")],
                icon: None,
            },
            Project {
                name: "Sprout UEFI bootloader",
                blurb: "I extended my fork of Edera’s Sprout with a read-only ZFS reader from moss, a driver blocklist and tests that boot under virtual UEFI firmware.",
                tags: &["Rust", "UEFI", "ZFS", "OVMF"],
                links: &[github("https://github.com/tyler274/sprout")],
                icon: None,
            },
            Project {
                name: "ElyLD",
                blurb: "My fork of the Wild ELF linker patches existing outputs for incremental builds. It also links the Linux kernel and glibc shared libraries for NixOS.",
                tags: &["Rust", "ELF", "Linux", "NixOS"],
                links: &[github("https://github.com/tyler274/ElyLD")],
                icon: None,
            },
            Project {
                name: "ElyMalloc",
                blurb: "In my fork of Microsoft mimalloc v3, I rewrote the allocator in Rust while retaining its C interface. Bounded Kani checks cover allocation size and address calculations.",
                tags: &["Rust", "C ABI", "Kani", "WebAssembly"],
                links: &[github("https://github.com/tyler274/ElyMalloc")],
                icon: None,
            },
            Project {
                name: "gssproxy",
                blurb: "My fork of gssproxy includes a Rust rewrite of the authentication proxy and its interposer. It calls the MIT Kerberos and GSSAPI C libraries through Rust bindings.",
                tags: &["Rust", "Kerberos", "GSSAPI"],
                links: &[github("https://github.com/tyler274/gssproxy")],
                icon: None,
            },
        ],
    },
];

pub const EXPERIENCE: &[Role] = &[
    Role {
        company: "Coda Health",
        location: "Remote",
        title: "Founding Senior Software Engineer",
        period: "October 2026 – November 2026",
        points: &[
            "Built Coda Health's full-stack Rust clinical platform to MVP in under two months \
             before moving on to focus on my own vision: clinician and patient web apps, \
             Axum backend services, multi-tenant PostgreSQL with vector search, real-time \
             event streaming, privacy-preserving push notifications, and Apple Health / \
             Android Health Connect bridges.",
            "Engineered the platform's tool-calling AI assistant, local semantic search, \
             medical document extraction pipeline, health-portal and browser integrations, \
             and synchronized care workflows backed by TLA+ formal models, PostgreSQL \
             crash-recovery suites, Android emulator tests, and automated browser verification.",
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
            "Owned end-to-end development and launched the product pilots of AI voice agents \
             for patient intake and scheduling across two U.S. clinical networks.",
            "Full-stack development plus operations and infrastructure management in \
             TypeScript, React, and Node.js.",
        ],
    },
    Role {
        company: "Freelance Engineer & Independent Game Developer",
        location: "Remote",
        title: "Independent Contractor",
        period: "Oct 2024 – Present",
        points: &[
            "Building the Elysian systems stack in safe Rust: Elysian Studio (AGPL rewrite \
             of Bambu Studio with wgpu Vulkan slicing and open LAN printer I/O), ElyMalloc \
             (pure-Rust mimalloc v3 drop-in with always-on MI_SECURE mitigations and a \
             NixOS malloc provider), and ElyLD (GNU-ld-compatible incremental ELF linker \
             for Linux vmlinux, glibc DSOs, and NixOS stdenv).",
            "Leading a from-scratch Rust rewrite of gssproxy, the GSSAPI/Kerberos proxy \
             daemon and its mechglue interposer: a memory-safe, drop-in replacement across \
             a multi-crate workspace, with FFI to MIT krb5/GSSAPI and Kani formal \
             verification of the security-critical XDR/gssx wire codec.",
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
            "LLM agent harnesses",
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
        use std::collections::HashSet;

        let mut names = HashSet::new();
        let mut destinations = HashSet::new();
        for group in PROJECTS {
            assert!(!group.title.trim().is_empty() && !group.projects.is_empty());
            for p in group.projects {
                assert!(
                    !p.name.trim().is_empty() && names.insert(p.name),
                    "{}",
                    p.name
                );
                assert!(
                    !p.blurb.trim().is_empty(),
                    "missing description: {}",
                    p.name
                );
                assert!(!p.tags.is_empty() && p.tags.iter().all(|tag| !tag.trim().is_empty()));
                assert!(!p.links.is_empty(), "missing links: {}", p.name);
                for link in p.links {
                    assert!(!link.label.trim().is_empty());
                    assert!(
                        destinations.insert(link.href),
                        "duplicate link: {}",
                        link.href
                    );
                    assert!(
                        (link.href.starts_with('/') && !link.href.starts_with("//"))
                            || (link.external && link.href.starts_with("https://")),
                        "invalid project destination: {}",
                        link.href
                    );
                }
            }
        }
        assert!(!names.is_empty());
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
