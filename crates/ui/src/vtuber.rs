//! Lightweight entry page for the standalone studio and model-free viewer.

use leptos::prelude::*;
use leptos_meta::Title;

#[cfg(any(feature = "csr", feature = "hydrate"))]
use crate::sections::open_site_or_external;
use crate::sections::{Footer, NavBar};

pub const STUDIO_HREF: &str = "/vtuber/studio/";
pub const DEMO_HREF: &str = "/vtuber/demo/";
const DEMO_NOTICE_HREF: &str = "/vtuber/demo/NOTICE.txt";
pub const AYAGAMI_REPOSITORY: &str = "https://github.com/AyagamiDev/ayagami";

const HEADING: &str = "text-2xl font-semibold text-white";
const LINK: &str = "text-cyan-400 underline";

pub(crate) fn open_studio(event: leptos::ev::MouseEvent) {
    if crate::sections::open_site_or_external(STUDIO_HREF) {
        event.prevent_default();
    }
}

#[component]
pub fn VtuberPage() -> impl IntoView {
    view! {
        <Title text="VTuber Studio | dabney.moe" />
        <NavBar />
        <article class="mx-auto max-w-5xl px-6 py-20 text-slate-300">
            <header class="space-y-4">
                <p class="text-sm font-semibold uppercase tracking-widest text-cyan-400">"Tools / Avatar recording"</p>
                <h1 class="text-4xl font-bold tracking-tight text-white sm:text-5xl">"VTuber Studio"</h1>
                <p class="max-w-3xl text-lg leading-relaxed">
                    "Try Aha in 3D or open your own Live2D ZIP. Preview expressions without a camera or microphone."
                </p>
                <a href=STUDIO_HREF rel="external" on:click=open_studio class="inline-block rounded-lg bg-cyan-300 px-5 py-3 font-semibold text-slate-950">"Open VTuber Studio"</a>
                <p class="max-w-3xl leading-relaxed">
                    "For a take, connect the local MeanVC2 converted microphone. Download the avatar video with sound and a separate FLAC. Optional camera tracking drives expressions without putting webcam footage in the recording."
                </p>
                <nav class="flex flex-wrap gap-5" aria-label="Studio resources">
                    <a class=LINK href="/tools/voice-lab">"Explore Voice Lab"</a>
                    <a class=LINK href="https://github.com/tyler274/DabneyMoeWebsite/blob/main/docs/vtuber-hair.md">"How Aha's hair moves"</a>
                </nav>
            </header>

            <section class="mt-12 space-y-4 leading-relaxed" aria-labelledby="demo-heading">
                <h2 id="demo-heading" class=HEADING>"Open the viewer"</h2>
                <div class="space-y-4 rounded-xl border border-slate-800 bg-slate-900 p-6">
                    <p>
                        "The viewer ships with no model and no character. Open a model archive of your own. The viewer reads it locally on your device and does not upload it."
                    </p>
                    <p>
                        // `rel="external"` keeps the Leptos router from treating
                        // this static app as one of its own routes.
                        <a
                            class="inline-block rounded-full bg-cyan-500 px-6 py-3 font-semibold text-slate-950 transition hover:bg-cyan-400"
                            href=DEMO_HREF
                            rel="external"
                            on:click=move |_ev| {
                                #[cfg(any(feature = "csr", feature = "hydrate"))]
                                if open_site_or_external(DEMO_HREF) {
                                    _ev.prevent_default();
                                }
                            }
                        >
                            "Open the model viewer"
                        </a>
                    </p>
                    <p class="text-sm text-slate-400">
                        "Powered by "
                        <a class=LINK href=AYAGAMI_REPOSITORY target="_blank" rel="noopener">"Ayagami"</a>
                        ", an open-source 2D puppet renderer written in Rust, copyright The Ayagami Project Contributors, used under the MIT or Apache-2.0 licence. The viewer is an unmodified build of its demo app, pinned to one upstream commit: "
                        <a
                            class=LINK
                            href=DEMO_NOTICE_HREF
                            rel="external"
                            on:click=move |_ev| {
                                #[cfg(any(feature = "csr", feature = "hydrate"))]
                                if open_site_or_external(DEMO_NOTICE_HREF) {
                                    _ev.prevent_default();
                                }
                            }
                        >
                            "build details and licence notices"
                        </a>
                        "."
                    </p>
                    <p class="text-sm text-slate-400">
                        "The viewer is compatible with the Live2D model format. It is not affiliated with or endorsed by Live2D Inc.; Live2D is a trademark of Live2D Inc., named here only to describe file-format compatibility."
                    </p>
                </div>
            </section>
        </article>
        <Footer />
    }
}
