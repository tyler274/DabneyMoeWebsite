//! Leptos UI components for Voice Lab (SSR, hydrate, and CSR).

use leptos::{ev, html, prelude::*};
use voice_lab_core::{
    engine_name, percentile, replay_name, snapshot, Engine, Line, Pair, Reference, Replay,
};

fn results(rows: &[Engine], paced: bool) -> impl IntoView {
    rows.iter().map(|row| {
        let engine = &row.id;
        let group = if paced { &row.paced } else { &row.full };
        let rtf = group.median_rtf;
        let gaps = group.median_gap_ms;
        let resemblance = group.median_similarity.expect("warm similarity");
        let flags = group.asr_mismatches;
        view! {
            <article class="rounded-2xl border border-white/15 bg-slate-900/70 p-5">
                <h3 class="font-semibold text-white">{engine_name(engine)}</h3>
                <p class="mt-4 text-3xl font-semibold tracking-tight text-cyan-300">{format!("{:.3} s", group.median_first_s)}</p>
                <p class="mt-1 text-sm text-slate-300">{format!("Range {:.3} to {:.3} s", group.min_first_s, group.max_first_s)}</p>
                <dl class="mt-4 grid grid-cols-[1fr_auto] gap-y-2 border-t border-white/10 pt-4 text-sm">
                    <dt>"Real-time factor"</dt><dd>{format!("{rtf:.3}")}</dd>
                    <dt>"Playback gaps"</dt><dd>{format!("{gaps:.0} ms")}</dd>
                    <dt>"ASR flags"</dt><dd>{format!("{flags} of {}",group.runs)}</dd>
                    <dt>"Resemblance"</dt><dd>{format!("{resemblance:.3}")}</dd>
                </dl>
            </article>
        }
    }).collect_view()
}

fn replay(run: Replay) -> impl IntoView {
    let name = replay_name(&run.configuration);
    let count = run.delays_ms.len();
    let late = run.delays_ms.iter().filter(|&&v| v > 500.).count();
    let delay = |p| percentile(run.delays_ms.iter().copied(), p);
    let median = delay(0.5);
    let p95 = delay(0.95);
    let max = delay(1.);
    view! {
        <article class="border-t border-white/15 py-5">
            <div class="flex flex-wrap justify-between gap-2">
                <h3 class="font-semibold text-white">{name}</h3>
                <p class="text-amber-200">{format!("{late} of {count} late · {} underruns",run.underruns)}</p>
            </div>
            <div aria-hidden="true" class="relative my-4 h-3 rounded-full bg-slate-800">
                <div class="h-full rounded-full bg-cyan-400" style:width=format!("{}%",median/6.)></div>
                <div class="absolute -top-1 h-5 w-0.5 bg-amber-200" style="left:83.333333%"></div>
            </div>
            <p class="text-sm">{format!("Median {median:.0} ms · 95th percentile {p95} ms · Max {max:.0} ms")}</p>
        </article>
    }
}

#[derive(Clone, Copy)]
struct Player {
    audio: NodeRef<html::Audio>,
    status: RwSignal<&'static str>,
    request: StoredValue<(u64, &'static str)>,
}

const IDLE: &str = "Choose a clip to listen.";
#[cfg(any(
    all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate")),
    all(test, feature = "ssr")
))]
const FAILED: &str = "Audio unavailable. Press the clip button to retry or choose another clip.";

impl Player {
    // A new selection can reuse the same URL, including an A-B-A switch.
    fn select(self, label: &'static str) -> u64 {
        let id = self.request.get_value().0.wrapping_add(1);
        self.request.set_value((id, label));
        self.status.set(label);
        id
    }

    fn reset(self) {
        self.select(IDLE);
        #[cfg(all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate")))]
        if let Some(audio) = self.audio.get_untracked() {
            let _ = audio.pause();
            let _ = audio.remove_attribute("src");
            audio.load();
        }
    }

    fn play(self, path: &str, label: &'static str) {
        let id = self.select(label);
        #[cfg(all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate")))]
        if let Some(audio) = self.audio.get_untracked() {
            use wasm_bindgen::JsCast;
            use wasm_bindgen_futures::{spawn_local, JsFuture};

            audio.set_src(&format!("/voice-lab/{path}"));
            // Call play inside the user gesture; only await its result later.
            let result = audio.play();
            spawn_local(async move {
                let outcome = match result {
                    Ok(promise) => JsFuture::from(promise).await,
                    Err(error) => Err(error),
                };
                let Err(error) = outcome else { return };
                if error
                    .dyn_ref::<web_sys::DomException>()
                    .is_none_or(|e| e.name() != "AbortError")
                {
                    self.failed(id);
                }
            });
        }
        #[cfg(not(all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate"))))]
        let _ = (path, id);
    }

    #[cfg(any(
        all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate")),
        all(test, feature = "ssr")
    ))]
    fn failed(self, id: u64) {
        // Navigation disposes the request along with the listening section.
        if self
            .request
            .try_get_value()
            .is_some_and(|current| current.0 == id)
        {
            self.status.set(FAILED);
        }
    }
}

#[component]
fn Listening(lines: Vec<Line>, reference: Reference) -> impl IntoView {
    let reference_path = StoredValue::new(reference.clip);
    let line = RwSignal::new(0usize);
    let pair = RwSignal::new(0usize);
    let revealed = RwSignal::new(false);
    let audio = NodeRef::<html::Audio>::new();
    let status = RwSignal::new(IDLE);
    let request = StoredValue::new((0, IDLE));
    let player = Player {
        audio,
        status,
        request,
    };
    let lines = StoredValue::new(lines);
    let select = move |signal: RwSignal<usize>, value: String| {
        if let Ok(index) = value.parse() {
            player.reset();
            revealed.set(false);
            signal.set(index);
        }
    };
    let button = "min-h-12 rounded-xl border border-cyan-300/50 bg-cyan-400/10 px-4 py-3 font-semibold text-cyan-100 hover:bg-cyan-400/20 focus-visible:outline-2 focus-visible:outline-cyan-200";
    view! {
        <section id="listen" class="scroll-mt-24 rounded-3xl border border-cyan-300/25 bg-slate-900/80 p-5 sm:p-8">
            <h2 class="text-2xl font-semibold text-white">"Which take sounds closer?"</h2>
            <p class="mt-2">"Each line has three engine pairs, each presented in both A/B orders. Compare first takes level-matched to -26 LUFS. Listen for timing and expression before revealing the engines. Your choices stay on this page."</p>
            <div class="my-5 flex flex-wrap gap-4">
                <label class="flex flex-col gap-1">"Line"
                    <select class="rounded-lg border border-white/20 bg-slate-950 p-3" on:change=move |ev| select(line,event_target_value(&ev))>
                        {lines.with_value(|all| all.iter().enumerate().map(|(i,l)|view!{<option value=i>{l.id.clone()}</option>}).collect_view())}
                    </select>
                </label>
                <label class="flex flex-col gap-1">"Blind pair"
                    <select class="rounded-lg border border-white/20 bg-slate-950 p-3" on:change=move |ev| select(pair,event_target_value(&ev))>
                        {lines.with_value(|all| (0..all[0].pairs.len()).map(|i|view!{<option value=i>{format!("Pair {}, order {}", i/2+1, i%2+1)}</option>}).collect_view())}
                    </select>
                </label>
            </div>
            <p class="text-sm font-semibold text-cyan-300">"A and B transcript"</p>
            <blockquote class="my-2 text-lg text-white">{move || lines.with_value(|all| all[line.get()].text.clone())}</blockquote>
            <p class="mb-5 text-sm">"Reference: "{reference.text}</p>
            <div class="grid gap-3 sm:grid-cols-3">
                <button type="button" class=button on:click=move |_| reference_path.with_value(|path|player.play(path,"Selected: reference"))>"Play reference"</button>
                {[(0,"Play A","Selected: A"),(1,"Play B","Selected: B")].into_iter().map(|(side,title,label)|view!{
                    <button type="button" class=button on:click=move |_| lines.with_value(|all| {
                        let selected = &all[line.get_untracked()].pairs[pair.get_untracked()];
                        player.play(if side == 0 { &selected.a.clip } else { &selected.b.clip }, label)
                    })>{title}</button>
                }).collect_view()}
            </div>
            <p class="my-3 text-sm" role="status">{move || status.get()}</p>
            <audio node_ref=player.audio controls preload="none" class="w-full" aria-label="Selected Voice Lab clip"
                on:playing=move |_| {
                    if let Some((_, label)) = request.try_get_value() {
                        status.set(label);
                    }
                }
                on:error=move |_| {
                    #[cfg(all(target_arch = "wasm32", any(feature = "csr", feature = "hydrate")))]
                    if audio.try_get_untracked().flatten().and_then(|a| a.error())
                        .is_some_and(|error| error.code() != web_sys::MediaError::MEDIA_ERR_ABORTED)
                    {
                        status.set(FAILED);
                    }
                }
            ></audio>
            <p class="my-3 text-sm">"Tab to a button, then press Enter or Space. Use the player to pause or seek."</p>
            <button
                type="button"
                class=button
                aria-expanded=move || revealed.get().to_string()
                on:click=move |_| revealed.update(|v| *v = !*v)
            >
                {move || if revealed.get() { "Hide engines" } else { "Reveal engines" }}
            </button>
            <p class="mt-3 font-medium text-white" aria-live="polite">{move || revealed.get().then(||lines.with_value(|all|{
                let Pair {a,b}=&all[line.get()].pairs[pair.get()];
                format!("A: {} · B: {}",engine_name(&a.engine),engine_name(&b.engine))
            }))}</p>
        </section>
    }
}

/// Main Voice Lab content view, decoupled from host site navigation chrome.
#[component]
pub fn VoiceLabView(
    runtime_available: bool,
    studio_href: &'static str,
    on_open_studio: Callback<ev::MouseEvent>,
) -> impl IntoView {
    let data = snapshot();
    let warm = results(&data.engines, false);
    let paced = results(&data.engines, true);
    let cold = data.engines.iter().map(|r|view!{
        <li class="flex flex-wrap justify-between gap-2 border-b border-white/10 py-2"><span>{engine_name(&r.id)}</span><strong>{format!("{:.3} s",r.cold.median_first_s)}</strong></li>
    }).collect_view();
    view! {
        <div class="mx-auto max-w-6xl space-y-12 px-5 py-16 leading-relaxed text-slate-300 tabular-nums sm:px-8">
            <header class="max-w-3xl">
                <p class="font-semibold uppercase tracking-widest text-cyan-300">"Aha / Nihilux · RTX 4090"</p>
                <h1 class="my-4 text-5xl font-bold tracking-tight text-white sm:text-6xl">"Voice Lab"</h1>
                <p class="text-xl">"Standalone OmniVoice started speaking first on complete lines. Chatterbox Turbo led when text arrived in clauses. Which sounds more like the speaker?"</p>
                <nav class="mt-5 flex flex-wrap gap-5 text-cyan-300 underline underline-offset-4" aria-label="Voice Lab sections"><a href="#listen">"Listen blind"</a><a href="#live">"Explore live delay"</a><a href=studio_href rel="external" on:click=move |ev| on_open_studio.run(ev)>"Open VTuber Studio"</a></nav>
            </header>
            <section>
                <h2 class="text-2xl font-semibold text-white">"Time to first speech"</h2>
                <p class="my-3">"Median of 20 warm requests per setup: four complete lines, five trials each. The clock includes leading silence, but not speaker hardware latency."</p>
                <div class="grid gap-4 md:grid-cols-3">{warm}</div>
                <div class="mt-5 space-y-2 text-sm">
                    <p>"Real-time factor is generation time divided by audio duration. Below 1 means faster than playback. Gaps count waiting between chunks, not pauses in speech. Both are medians per request."</p>
                    <p>"ASR flags count Whisper transcript mismatches, not confirmed errors. Resemblance is median Resemblyzer cosine similarity against two held-out recordings. It measures speaker identity, not acting."</p>
                </div>
            </section>
            <Listening lines=data.lines reference=data.reference />
            <section>
                <h2 class="text-2xl font-semibold text-white">"When the text arrives in clauses"</h2>
                <p class="my-3">"Five warm trials per setup, including waits for text. Turbo began sooner, but playback stalled between clauses."</p>
                <div class="grid gap-4 md:grid-cols-3">{paced}</div>
                <h2 class="mt-8 text-xl font-semibold text-white">"Cold starts"</h2>
                <p>"One first request per setup, excluded from the warm medians."</p>
                <ul class="mt-3 max-w-xl">{cold}</ul>
            </section>
            <section id="live" class="scroll-mt-24">
                <h2 class="text-2xl font-semibold text-white">"MeanVC2 missed the live deadline"</h2>
                <p class="my-3">"Each five-minute replay matched 97 speech starts from software capture to virtual microphone output. The 380 ms buffer prevented underruns, but more than half the starts exceeded 500 ms. No configuration passed."</p>
                <p class="mb-4 text-sm text-amber-200">"Bars show median onset delay from 0 to 600 ms. The marker is the 500 ms deadline."</p>
                {data.live.into_iter().map(replay).collect_view()}
                <p class="text-sm">"One replay per configuration. No physical microphone, network or call was tested. Time-aligned listening examples cannot demonstrate latency."</p>
            </section>
            <nav aria-label="Research sources" class="flex flex-wrap gap-5 text-cyan-300 underline underline-offset-4">
                <a href="https://github.com/tyler274/voice-lab/releases/tag/v1">"Download recordings and measurements (v1)"</a>
                <a href="https://github.com/tyler274/voice-lab/tree/405aaebe903ed74113e088046658fdcb3a37bf41">"Experiment code and methods"</a>
            </nav>
            {runtime_available.then(|| view! {
            <section class="max-w-3xl space-y-3 rounded-2xl border border-white/15 bg-slate-900/70 p-6">
                <h2 class="text-2xl font-semibold text-white">"Try local speech generation"</h2>
                <p>"Experimental OmniVoice Q8_0 on your GPU, separate from the recorded CUDA trials. Requires desktop WebGPU with shader-f16, JSPI, shared WASM memory and several GB of free memory. You select a 1.35 GB GGUF locally. No prompt or audio uploads."</p>
                <p>"You may generate your own text in Aha’s voice on dabney.moe. This permission applies only to this website and does not grant general reuse rights. Do not impersonate others."</p>
                <p>"Model weights: CC BY-NC, noncommercial use only. "<a class="text-cyan-300 underline" rel="external noreferrer" href="https://huggingface.co/k2-fsa/OmniVoice/tree/3fc979d1cd72492cd679c5ac2611e0d7ac047ba1">"Model terms"</a>" · "<a class="text-cyan-300 underline" rel="external noreferrer" href="/tools/voice-lab/notices.txt">"Runtime and recording notices"</a></p>
                <a class="inline-block rounded-lg bg-cyan-300 px-4 py-2 font-semibold text-slate-950" rel="external noreferrer" href="/tools/voice-lab/local">"Opt in and check this device"</a>
            </section>
            })}
        </div>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_play_request_can_report_failure() {
        let owner = Owner::new();
        let player = owner.with(|| Player {
            audio: NodeRef::new(),
            status: RwSignal::new(IDLE),
            request: StoredValue::new((0, IDLE)),
        });
        let first = player.select("A");
        let second = player.select("B");
        let current = player.select("A");
        player.failed(first);
        player.failed(second);
        assert_eq!(player.status.get_untracked(), "A");
        player.failed(current);
        assert_eq!(player.status.get_untracked(), FAILED);
        let retry = player.select("A");
        assert_eq!(player.status.get_untracked(), "A");
        player.reset();
        player.failed(retry);
        assert_eq!(player.status.get_untracked(), IDLE);
        let last = player.select("B");
        owner.cleanup();
        player.failed(last);
        assert!(player.status.try_get_untracked().is_none());
    }
}
