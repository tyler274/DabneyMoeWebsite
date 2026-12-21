use crate::sections::{Footer, NavBar};
use leptos::prelude::*;
use leptos_meta::Title;
use voice_lab_ui::VoiceLabView;

#[component]
pub fn VoiceLabPage() -> impl IntoView {
    let runtime_available = use_context::<crate::VoiceRuntimeAvailable>()
        .unwrap_or_default()
        .0;
    let on_open_studio = Callback::new(crate::vtuber::open_studio);
    view! {
        <Title text="Voice Lab | dabney.moe" />
        <NavBar />
        <VoiceLabView
            runtime_available=runtime_available
            studio_href=crate::vtuber::STUDIO_HREF
            on_open_studio=on_open_studio
        />
        <Footer />
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use leptos_router::location::RequestUrl;

    #[test]
    fn route_renders_results_and_one_sourceless_player() {
        Owner::new().with(|| {
            provide_context(RequestUrl::new("/tools/voice-lab"));
            let html = view! { <crate::App /> }.to_html();
            for expected in [
                "1.174 s",
                "1.441 s",
                "1.622 s",
                "49 of 97 late · 0 underruns",
                "Pair 1, order 1",
                "Pair 3, order 2",
                "Reveal engines",
                "preload=\"none\"",
            ] {
                assert!(html.contains(expected), "missing {expected}");
            }
            assert_eq!(html.matches("<audio").count(), 1);
            assert!(!html.contains(".wav"));
            assert!(!html.contains("A: Standalone"));
            assert!(!html.contains("Try local speech generation"));
            assert!(!html.contains("/tools/voice-lab/local"));
        });
    }

    #[test]
    fn generation_cta_appears_only_when_runtime_is_available() {
        Owner::new().with(|| {
            provide_context(RequestUrl::new("/tools/voice-lab"));
            provide_context(crate::VoiceRuntimeAvailable(true));
            let html = view! { <crate::App /> }.to_html();
            assert!(html.contains("Try local speech generation"));
            assert!(html.contains("/tools/voice-lab/local"));
            assert!(html.contains("This permission applies only to this website"));
            assert!(html.contains("does not grant general reuse rights"));
        });
    }
}
