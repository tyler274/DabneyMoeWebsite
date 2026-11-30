use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_location;

use crate::commissions::{CommissionsMenu, COMMISSIONS_LINKS};
use crate::consent::OpenConsentButton;
use crate::data::{
    ABOUT, ABOUT_PHOTO, EXPERIENCE, EXPERTISE, PROFILE_PHOTO, PROJECTS, SERVICES, SKILLS, SUMMARY,
    TAGLINE,
};
use crate::i18n::{t, use_locale, LanguageSwitcher, Msg};
use crate::tools::{ToolsMenu, TOOLS_LINKS};
use crate::AppShellMode;

/// On WASM builds, attempt to open `url` via the Tauri opener plugin, exposed
/// on `window.__TAURI__` (requires `app.withGlobalTauri = true`). Returns `true`
/// if the call was dispatched (so the caller can `prevent_default` on the
/// originating DOM event), `false` otherwise (e.g. running in a plain browser;
/// let the standard `href` behaviour take over).
#[cfg(any(feature = "csr", feature = "hydrate"))]
pub(crate) fn try_tauri_open(url: &str) -> bool {
    use js_sys::{Function, Object, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    let win = match web_sys::window() {
        Some(w) => w,
        None => return false,
    };
    let tauri =
        Reflect::get(win.as_ref(), &JsValue::from_str("__TAURI__")).unwrap_or(JsValue::UNDEFINED);
    if tauri.is_undefined() || tauri.is_null() {
        return false;
    }

    // Preferred path: the opener plugin's guest JS, `opener.openUrl(url)`.
    let opener = Reflect::get(&tauri, &JsValue::from_str("opener")).unwrap_or(JsValue::UNDEFINED);
    if !opener.is_undefined() && !opener.is_null() {
        let open_url =
            Reflect::get(&opener, &JsValue::from_str("openUrl")).unwrap_or(JsValue::UNDEFINED);
        if let Some(f) = open_url.dyn_ref::<Function>() {
            if f.call1(&opener, &JsValue::from_str(url)).is_ok() {
                return true;
            }
        }
    }

    // Fallback: the core IPC bridge, invoking the plugin command directly.
    let core = Reflect::get(&tauri, &JsValue::from_str("core")).unwrap_or(JsValue::UNDEFINED);
    if core.is_undefined() || core.is_null() {
        return false;
    }
    let invoke = Reflect::get(&core, &JsValue::from_str("invoke")).unwrap_or(JsValue::UNDEFINED);
    let invoke = match invoke.dyn_ref::<Function>() {
        Some(f) => f,
        None => return false,
    };
    let args = Object::new();
    let _ = Reflect::set(&args, &JsValue::from_str("path"), &JsValue::from_str(url));
    invoke
        .call2(
            &core,
            &JsValue::from_str("plugin:opener|open_url"),
            args.as_ref(),
        )
        .is_ok()
}

pub const EMAIL: &str = "tp@dabney.moe";
pub const GITHUB: &str = "https://github.com/tyler274";
pub const LINKEDIN: &str = "https://linkedin.com/in/tyler-port-9a795455";

/// Public, externally-resolvable resume URL. Used when handing the download
/// off to the system browser from the Tauri app, since bundled assets live at
/// the internal `tauri.localhost` origin that an external browser can't reach.
pub const SITE_ORIGIN: &str = "https://dabney.moe";
pub const RESUME_PUBLIC_URL: &str = "https://dabney.moe/resume.pdf";

#[cfg(any(feature = "csr", feature = "hydrate"))]
pub(crate) fn open_site_or_external(path_or_url: &str) -> bool {
    let target = if path_or_url.starts_with('/') {
        format!("{SITE_ORIGIN}{path_or_url}")
    } else {
        path_or_url.to_string()
    };
    try_tauri_open(&target)
}

#[cfg(not(any(feature = "csr", feature = "hydrate")))]
#[allow(dead_code)]
pub(crate) fn open_site_or_external(_path_or_url: &str) -> bool {
    false
}

const MOBILE_NAV_LINK: &str =
    "block rounded-lg px-3 py-2.5 text-slate-300 transition hover:bg-white/5 hover:text-white";
const MOBILE_NAV_SUBLINK: &str =
    "block rounded-xl py-2 ps-5 pe-3 text-sm text-slate-200 transition hover:bg-white/[0.06] hover:text-white";
const NAV_MENU_ITEM: &str =
    "block rounded-xl border border-transparent px-3 py-2 text-slate-200 transition hover:border-white/10 hover:bg-white/[0.06] hover:text-white focus:border-white/15 focus:bg-white/[0.06] focus:text-white focus:outline-none";
const NAV_MENU_ITEM_ACTIVE: &str =
    "block rounded-xl border border-cyan-400/35 bg-cyan-500/10 px-3 py-2 text-white transition hover:bg-cyan-500/15 hover:text-white focus:bg-cyan-500/15 focus:text-white focus:outline-none";

/// Which desktop navbar dropdown is open. One signal owns the choice, so
/// opening one menu closes the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenNavMenu {
    None,
    Commissions,
    Tools,
}

impl OpenNavMenu {
    /// The menu state after clicking `menu`'s button: open it, or close it
    /// when it is already open.
    #[must_use]
    pub const fn toggled(self, menu: Self) -> Self {
        match (self, menu) {
            (Self::Commissions, Self::Commissions) | (Self::Tools, Self::Tools) => Self::None,
            _ => menu,
        }
    }

    const fn dom_id(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Commissions => "nav-menu-commissions",
            Self::Tools => "nav-menu-tools",
        }
    }

    const fn trigger_dom_id(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Commissions => "nav-trigger-commissions",
            Self::Tools => "nav-trigger-tools",
        }
    }
}

const MOBILE_NAV_TRIGGER_ID: &str = "mobile-nav-toggle";

/// One in-site page linked from a navbar dropdown and the mobile menu.
pub struct NavMenuLink {
    pub href: &'static str,
    pub label: &'static str,
    pub msg: Option<Msg>,
    /// Concise 1-line description rendered underneath the item title.
    pub subtitle: Option<&'static str>,
    /// Optional subtle group heading rendered above this item in dropdowns and mobile drawers.
    pub section: Option<Msg>,
    /// Desktop column index (`0` = primary/left column, `1` = secondary/right column).
    pub column: u8,
    /// When `true`, render a full-document `<a rel="external">` instead of a
    /// client-side Leptos router `<A>` (for standalone static WASM apps like `/dux/`).
    pub external: bool,
}

fn route_matches_nav_href(current_path: &str, href: &str) -> bool {
    let cur = current_path.trim_end_matches('/');
    let target = href.trim_end_matches('/');
    if cur == target {
        return true;
    }
    (target == "/clinical/diabetes" && cur == "/diabetes")
        || (target == "/demo" && cur == "/investors")
}

/// A desktop navbar dropdown whose open state lives in the navbar's shared
/// [`OpenNavMenu`] signal.
#[component]
pub fn NavDropdown(
    label: &'static str,
    #[prop(optional)] label_msg: Option<Msg>,
    menu: OpenNavMenu,
    open: RwSignal<OpenNavMenu>,
    links: &'static [NavMenuLink],
    width: &'static str,
) -> impl IntoView {
    let locale = use_locale();
    let location = use_location();
    let is_open = move || open.get() == menu;
    let close = move |_| open.set(OpenNavMenu::None);
    let label_text = move || match label_msg {
        Some(msg) => t(locale.get(), msg),
        None => label,
    };
    let has_two_columns = links.iter().any(|link| link.column > 0);
    let is_group_active = move || {
        let path = location.pathname.get();
        links
            .iter()
            .any(|link| route_matches_nav_href(&path, link.href))
    };

    let render_column = move |col: u8| {
        links
            .iter()
            .filter(move |link| link.column == col)
            .enumerate()
            .map(move |(idx, link)| {
                let section_header = link.section.map(|sec_msg| {
                    let cls = if idx == 0 {
                        "px-3 pt-1 pb-1.5 text-[10px] font-semibold uppercase tracking-widest text-slate-400"
                    } else {
                        "mt-2.5 border-t border-white/10 px-3 pt-3 pb-1.5 text-[10px] font-semibold uppercase tracking-widest text-slate-400"
                    };
                    view! {
                        <p role="presentation" class=cls>
                            {move || t(locale.get(), sec_msg)}
                        </p>
                    }
                });
                let text = move || match link.msg {
                    Some(msg) => t(locale.get(), msg),
                    None => link.label,
                };
                let subtitle = link.subtitle;
                let href = link.href;
                let item_cls = move || {
                    if route_matches_nav_href(&location.pathname.get(), href) {
                        NAV_MENU_ITEM_ACTIVE
                    } else {
                        NAV_MENU_ITEM
                    }
                };
                let inner = move || {
                    let active = route_matches_nav_href(&location.pathname.get(), href);
                    view! {
                        <span class="flex items-center justify-between gap-2 text-sm font-medium leading-tight">
                            <span>{text()}</span>
                            {active.then(|| view! {
                                <span
                                    aria-hidden="true"
                                    class="h-1.5 w-1.5 shrink-0 rounded-full bg-cyan-400"
                                />
                            })}
                        </span>
                        {subtitle.map(|sub| view! {
                            <span class="mt-0.5 block text-[11px] font-normal leading-snug text-slate-400">
                                {sub}
                            </span>
                        })}
                    }
                };
                let item_view = if link.external {
                    view! {
                        <a
                            href=href
                            rel="external"
                            class=item_cls
                            role="menuitem"
                            on:click=move |_ev| {
                                #[cfg(any(feature = "csr", feature = "hydrate"))]
                                if open_site_or_external(href) {
                                    _ev.prevent_default();
                                }
                                open.set(OpenNavMenu::None);
                            }
                        >
                            {inner}
                        </a>
                    }
                    .into_any()
                } else {
                    view! {
                        <A href=href attr:class=item_cls attr:role="menuitem" on:click=close>
                            {inner}
                        </A>
                    }
                    .into_any()
                };
                view! {
                    {section_header}
                    {item_view}
                }
            })
            .collect_view()
    };

    view! {
        <div class="relative" data-nav-menu="">
            <button
                id=menu.trigger_dom_id()
                type="button"
                class=move || if is_open() || is_group_active() {
                    "flex items-center gap-1 font-medium text-white transition hover:text-white"
                } else {
                    "flex items-center gap-1 transition hover:text-white"
                }
                aria-expanded=move || is_open().to_string()
                aria-haspopup="menu"
                aria-controls=menu.dom_id()
                on:click=move |_| open.update(|current| *current = current.toggled(menu))
            >
                {label_text}
                <span class="text-[10px] opacity-70" aria-hidden="true">
                    {move || if is_open() { "▲" } else { "▼" }}
                </span>
            </button>
            <Show when=is_open>
                <div
                    id=menu.dom_id()
                    class=format!(
                        "absolute end-0 z-50 mt-2.5 {width} rounded-2xl border border-white/15 bg-slate-950/95 p-2.5 text-start shadow-2xl shadow-black/70 backdrop-blur-xl",
                    )
                    role="menu"
                    aria-label=label_text
                >
                    {if has_two_columns {
                        view! {
                            <div class="grid gap-3 sm:grid-cols-2">
                                <div class="space-y-0.5">{render_column(0)}</div>
                                <div class="space-y-0.5 sm:border-s sm:border-white/10 sm:ps-3">
                                    {render_column(1)}
                                </div>
                            </div>
                        }
                        .into_any()
                    } else {
                        view! { <div class="space-y-0.5">{render_column(0)}</div> }.into_any()
                    }}
                </div>
            </Show>
        </div>
    }
}

/// Mobile menu section listing the same pages as a desktop dropdown.
#[component]
fn MobileNavGroup(
    heading: &'static str,
    #[prop(optional)] heading_msg: Option<Msg>,
    links: &'static [NavMenuLink],
    mobile_open: RwSignal<bool>,
) -> impl IntoView {
    let locale = use_locale();
    let heading_text = move || match heading_msg {
        Some(msg) => t(locale.get(), msg),
        None => heading,
    };
    view! {
        <p class="px-3 pt-4 pb-1 text-xs font-semibold uppercase tracking-widest text-slate-400">
            {heading_text}
        </p>
        {links
            .iter()
            .enumerate()
            .map(|(idx, link)| {
                let section_header = link.section.map(|sec_msg| {
                    let cls = if idx == 0 {
                        "ps-5 pe-3 pt-1.5 pb-1 text-[10px] font-semibold uppercase tracking-widest text-slate-400"
                    } else {
                        "mx-3 mt-2 border-t border-white/10 ps-2 pe-0 pt-2.5 pb-1 text-[10px] font-semibold uppercase tracking-widest text-slate-400"
                    };
                    view! {
                        <p class=cls>
                            {move || t(locale.get(), sec_msg)}
                        </p>
                    }
                });
                let text = move || match link.msg {
                    Some(msg) => t(locale.get(), msg),
                    None => link.label,
                };
                let subtitle = link.subtitle;
                let href = link.href;
                let inner = move || view! {
                    <span class="block font-medium leading-tight">{text()}</span>
                    {subtitle.map(|sub| view! {
                        <span class="mt-0.5 block text-[11px] font-normal leading-snug text-slate-400">
                            {sub}
                        </span>
                    })}
                };
                let item_view = if link.external {
                    view! {
                        <a
                            href=href
                            rel="external"
                            class=MOBILE_NAV_SUBLINK
                            on:click=move |_ev| {
                                #[cfg(any(feature = "csr", feature = "hydrate"))]
                                if open_site_or_external(href) {
                                    _ev.prevent_default();
                                }
                                mobile_open.set(false);
                            }
                        >
                            {inner}
                        </a>
                    }
                    .into_any()
                } else {
                    view! {
                        <A href=href attr:class=MOBILE_NAV_SUBLINK on:click=move |_| mobile_open.set(false)>
                            {inner}
                        </A>
                    }
                    .into_any()
                };
                view! {
                    {section_header}
                    {item_view}
                }
            })
            .collect_view()}
    }
}

/// Closes navbar menus on Escape, on a click outside any dropdown, and when
/// the route changes.
fn close_nav_menus_on_dismiss(open: RwSignal<OpenNavMenu>, mobile_open: RwSignal<bool>) {
    let location = use_location();
    Effect::new(move |_| {
        location.pathname.track();
        open.set(OpenNavMenu::None);
        mobile_open.set(false);
    });

    #[cfg(any(feature = "csr", feature = "hydrate"))]
    {
        use wasm_bindgen::JsCast;

        let focus_element_by_id = |id: &str| {
            if let Some(el) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(id))
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        };

        let escape = window_event_listener(leptos::ev::keydown, move |ev| {
            if ev.key() == "Escape" {
                let previous_menu = open.get_untracked();
                let was_mobile_open = mobile_open.get_untracked();
                open.set(OpenNavMenu::None);
                mobile_open.set(false);
                let trigger_id = match previous_menu {
                    OpenNavMenu::Commissions | OpenNavMenu::Tools => {
                        Some(previous_menu.trigger_dom_id())
                    }
                    OpenNavMenu::None if was_mobile_open => Some(MOBILE_NAV_TRIGGER_ID),
                    OpenNavMenu::None => None,
                };
                if let Some(id) = trigger_id {
                    focus_element_by_id(id);
                }
            }
        });
        let outside_click = window_event_listener(leptos::ev::click, move |ev| {
            if open.get_untracked() == OpenNavMenu::None {
                return;
            }
            let inside_menu = ev
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                .and_then(|element| element.closest("[data-nav-menu]").ok().flatten())
                .is_some();
            if !inside_menu {
                open.set(OpenNavMenu::None);
            }
        });
        on_cleanup(move || {
            escape.remove();
            outside_click.remove();
        });
    }
}

/// Canonical path to the crisp 512x512 Dabney.moe minimalist heraldic crest app icon.
pub const DABNEY_APP_ICON: &str = "/favicon.png";

/// Typed size scale for [`DabneyCrestBadge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrestSize {
    /// Compact `24x24` mark for footers and inline pills.
    Xs,
    /// `32x32` squircle for sticky navigation bars.
    Sm,
    /// `44x44` squircle for project cards and floating showcase pills.
    Md,
    /// `64x64` hero emblem for page headers and 404 states.
    Lg,
}

impl CrestSize {
    const fn frame_class(self) -> &'static str {
        match self {
            Self::Xs => "h-6 w-6 rounded-md",
            Self::Sm => "h-8 w-8 rounded-lg",
            Self::Md => "h-11 w-11 rounded-xl",
            Self::Lg => "h-16 w-16 rounded-2xl",
        }
    }
}

/// Framed squircle badge displaying the new Dabney.moe minimalist heraldic crest
/// app icon on its native `#01081b` midnight field with emerald rim lighting.
#[component]
pub fn DabneyCrestBadge(
    size: CrestSize,
    #[prop(default = true)] decorative: bool,
    #[prop(default = DABNEY_APP_ICON)] src: &'static str,
) -> impl IntoView {
    let frame_cls = format!(
        "inline-flex shrink-0 items-center justify-center overflow-hidden border border-emerald-400/40 bg-[#01081b] shadow-sm shadow-emerald-500/20 transition group-hover:border-cyan-300/60 {}",
        size.frame_class()
    );
    let alt = if decorative {
        ""
    } else {
        "Dabney.moe heraldic elephant crest"
    };
    let aria_hidden = decorative.then_some("true");

    view! {
        <span class=frame_cls aria-hidden=aria_hidden>
            <img
                src=src
                alt=alt
                class="h-full w-full object-cover"
                decoding="async"
            />
        </span>
    }
}

#[component]
pub fn NavBar() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    if app_mode == AppShellMode::ClinicalDemoApp {
        return view! { <DemoAppTopBar /> }.into_any();
    }

    let locale = use_locale();
    let mobile_open = RwSignal::new(false);
    let open_menu = RwSignal::new(OpenNavMenu::None);
    let toggle_mobile = move |_| mobile_open.update(|open| *open = !*open);
    let close_mobile = move |_| mobile_open.set(false);
    close_nav_menus_on_dismiss(open_menu, mobile_open);

    view! {
        <header class="sticky top-0 z-50 border-b border-white/5 bg-slate-950/75 backdrop-blur">
            <nav class="mx-auto flex max-w-5xl items-center justify-between gap-4 px-6 py-3.5">
                <a
                    href="/#top"
                    class="group inline-flex shrink-0 items-center gap-2.5 whitespace-nowrap text-lg font-semibold tracking-tight text-white"
                    on:click=close_mobile
                >
                    <DabneyCrestBadge size=CrestSize::Sm decorative=true />
                    <span class="whitespace-nowrap">
                        "Tyler Port"
                        <span class="text-cyan-400">"."</span>
                    </span>
                </a>
                <div class="hidden items-center gap-4 text-sm text-slate-300 md:flex lg:gap-6">
                    <a href="/#about" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavAbout)}</a>
                    <a href="/#expertise" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavExpertise)}</a>
                    <a href="/#services" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavServices)}</a>
                    <a href="/#projects" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavProjects)}</a>
                    <a href="/#experience" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavExperience)}</a>
                    <a href="/#skills" class="whitespace-nowrap transition hover:text-white">{move || t(locale.get(), Msg::NavSkills)}</a>
                    <CommissionsMenu open=open_menu />
                    <ToolsMenu open=open_menu />
                    <LanguageSwitcher compact=true />
                    <a
                        href="/#contact"
                        class="shrink-0 whitespace-nowrap rounded-full bg-cyan-500 px-4 py-1.5 font-medium text-slate-950 transition hover:bg-cyan-400"
                    >
                        {move || t(locale.get(), Msg::NavHireMe)}
                    </a>
                </div>
                <button
                    id=MOBILE_NAV_TRIGGER_ID
                    type="button"
                    class="rounded-lg p-2 text-slate-300 transition hover:bg-white/5 hover:text-white md:hidden"
                    aria-expanded=move || mobile_open.get().to_string()
                    aria-controls="mobile-nav"
                    aria-label=move || {
                        if mobile_open.get() {
                            t(locale.get(), Msg::NavCloseMenu)
                        } else {
                            t(locale.get(), Msg::NavOpenMenu)
                        }
                    }
                    on:click=toggle_mobile
                >
                    <span class="sr-only">
                        {move || {
                            if mobile_open.get() {
                                t(locale.get(), Msg::NavCloseMenu)
                            } else {
                                t(locale.get(), Msg::NavOpenMenu)
                            }
                        }}
                    </span>
                    <span class="text-xl leading-none" aria-hidden="true">
                        {move || if mobile_open.get() { "✕" } else { "☰" }}
                    </span>
                </button>
            </nav>
            <Show when=move || mobile_open.get()>
                <div
                    id="mobile-nav"
                    class="border-t border-white/5 bg-slate-950/95 px-6 py-4 md:hidden"
                >
                    <div class="mx-auto max-w-5xl space-y-1 text-sm">
                        <div class="mb-2 flex items-center justify-between border-b border-white/5 px-3 pb-3">
                            <span class="text-xs font-semibold uppercase tracking-widest text-slate-500">
                                {move || t(locale.get(), Msg::LanguageLabel)}
                            </span>
                            <LanguageSwitcher compact=true />
                        </div>

                        <a href="/#about" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavAbout)}
                        </a>
                        <a href="/#expertise" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavExpertise)}
                        </a>
                        <a href="/#services" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavServices)}
                        </a>
                        <a href="/#projects" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavProjects)}
                        </a>
                        <a href="/#experience" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavExperience)}
                        </a>
                        <a href="/#skills" class=MOBILE_NAV_LINK on:click=close_mobile>
                            {move || t(locale.get(), Msg::NavSkills)}
                        </a>

                        <MobileNavGroup
                            heading="Commissions"
                            heading_msg=Msg::NavCommissions
                            links=COMMISSIONS_LINKS
                            mobile_open=mobile_open
                        />
                        <MobileNavGroup
                            heading="Tools"
                            heading_msg=Msg::NavTools
                            links=TOOLS_LINKS
                            mobile_open=mobile_open
                        />

                        <a
                            href="/#contact"
                            class="mt-4 block rounded-full bg-cyan-500 px-4 py-2.5 text-center font-medium text-slate-950 transition hover:bg-cyan-400"
                            on:click=close_mobile
                        >
                            {move || t(locale.get(), Msg::NavHireMe)}
                        </a>
                    </div>
                </div>
            </Show>
        </header>
    }
    .into_any()
}

#[component]
fn DemoAppTopBar() -> impl IntoView {
    let locale = use_locale();
    let personal_mode = RwSignal::new(false);
    Effect::new(move |_| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            crate::health_bridge::probe_personal_health_bridge(move |_| {
                personal_mode.set(true);
            });
        }
    });

    view! {
        <header class="sticky top-0 z-50 border-b border-white/10 bg-slate-950/90 pt-[env(safe-area-inset-top)] backdrop-blur">
            <nav
                aria-label=move || t(locale.get(), Msg::SuiteAriaLabel)
                class="mx-auto flex max-w-4xl items-center justify-between gap-3 px-4 py-3 sm:px-6"
            >
                <A href="/" attr:class="inline-flex items-center gap-2.5">
                    <span class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl border border-emerald-400/40 bg-[#01081b] p-0.5 shadow-sm">
                        <img
                            src="/dabney-elephant.svg"
                            alt="Dabney.moe"
                            class="h-full w-full object-contain"
                        />
                    </span>
                    <span class="text-sm font-bold tracking-tight text-white sm:text-base">
                        "Dabney.moe"
                    </span>
                    {move || if personal_mode.get() {
                        view! {
                            <span
                                data-personal-app-badge="true"
                                class="rounded-full border border-cyan-400/40 bg-cyan-500/15 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-cyan-200"
                            >
                                {move || t(locale.get(), Msg::OnDeviceOnlyBadge)}
                            </span>
                        }
                        .into_any()
                    } else {
                        view! {
                            <span class="rounded-full border border-emerald-400/40 bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-emerald-300">
                                {move || t(locale.get(), Msg::ZeroPhiBannerBadge)}
                            </span>
                        }
                        .into_any()
                    }}
                </A>
                <div class="flex items-center gap-2 text-xs">
                    <LanguageSwitcher compact=true />
                    <A
                        href="/privacy"
                        attr:class="rounded-full border border-white/15 px-3 py-1.5 font-medium text-slate-200 transition hover:bg-white/5"
                    >
                        {move || t(locale.get(), Msg::FooterPrivacy)}
                    </A>
                </div>
            </nav>
        </header>
    }
}

#[component]
pub fn Hero() -> impl IntoView {
    view! {
        <section
            id="top"
            class="scroll-mt-20 relative overflow-hidden border-b border-white/5 px-6 py-24 sm:py-32"
        >
            <div class="pointer-events-none absolute inset-0 -z-10 bg-[radial-gradient(60%_50%_at_50%_0%,rgba(34,211,238,0.16),transparent),radial-gradient(45%_40%_at_82%_60%,rgba(16,185,129,0.12),transparent)]"></div>
            <div class="mx-auto grid max-w-5xl items-center gap-12 lg:grid-cols-[1fr_auto] lg:gap-16">
                <div>
                    <p class="mb-4 inline-flex items-center gap-2 rounded-full border border-cyan-400/30 bg-cyan-400/10 px-3 py-1 text-xs font-medium uppercase tracking-widest text-cyan-300">
                        "Available for full time, part time, freelance & contract work"
                    </p>
                    <h1 class="max-w-3xl text-4xl font-bold leading-tight tracking-tight text-white sm:text-6xl">
                        "Tyler Alamo Port"
                    </h1>
                    <p class="mt-4 text-xl font-medium text-cyan-300">{TAGLINE}</p>
                    <p class="mt-6 max-w-2xl text-lg leading-relaxed text-slate-300">{SUMMARY}</p>
                    <div class="mt-10 flex flex-wrap gap-4">
                        <a
                            href="#contact"
                            class="rounded-full bg-cyan-500 px-6 py-3 font-semibold text-slate-950 transition hover:bg-cyan-400"
                        >
                            "Start a project"
                        </a>
                        <a
                            href="/resume.pdf"
                            target="_blank"
                            rel="noopener"
                            on:click=move |_ev| {
                                // On Android WebViews, `target="_blank"` is silently
                                // swallowed. If Tauri's opener plugin is present, hand
                                // the URL off to the system browser. Bundled assets
                                // live at the internal `tauri.localhost` origin which
                                // an external browser can't resolve, so open the
                                // public URL instead.
                                #[cfg(any(feature = "csr", feature = "hydrate"))]
                                if try_tauri_open(RESUME_PUBLIC_URL) {
                                    _ev.prevent_default();
                                }
                            }
                            class="rounded-full border border-white/15 px-6 py-3 font-semibold text-white transition hover:border-white/40 hover:bg-white/5"
                        >
                            "Download résumé"
                        </a>
                    </div>
                </div>
                <div class="relative mx-auto w-full max-w-sm lg:max-w-none lg:w-80 xl:w-96">
                    <div class="absolute -inset-4 rounded-3xl bg-gradient-to-br from-emerald-400/20 via-cyan-400/20 to-transparent blur-2xl"></div>
                    <img
                        src=PROFILE_PHOTO
                        alt="Tyler Port standing on sand dunes"
                        class="relative aspect-[3/4] w-full rounded-2xl border border-white/10 object-cover shadow-2xl shadow-cyan-500/10"
                        loading="eager"
                    />
                    <a
                        href="/clinical"
                        class="group relative -mt-8 mx-3 flex items-center gap-3 rounded-2xl border border-emerald-400/35 bg-[#01081b]/95 px-3.5 py-2.5 shadow-xl shadow-black/50 backdrop-blur transition hover:border-cyan-300/60"
                    >
                        <DabneyCrestBadge size=CrestSize::Md decorative=true />
                        <div class="min-w-0 flex-1">
                            <p class="text-xs font-semibold tracking-tight text-white">
                                "Dabney.moe"
                            </p>
                            <p class="truncate text-[11px] text-slate-300">
                                "Clinical Workspace & Agentic Demo"
                            </p>
                        </div>
                        <span class="text-xs font-semibold text-emerald-300 transition group-hover:translate-x-0.5 group-hover:text-cyan-300">
                            "Explore →"
                        </span>
                    </a>
                </div>
            </div>
        </section>
    }
}

#[component]
pub fn About() -> impl IntoView {
    view! {
        <Section id="about" eyebrow="Who I am" title="About">
            <div class="grid items-center gap-10 lg:grid-cols-2 lg:gap-16">
                <div class="order-2 lg:order-1">
                    <p class="text-lg leading-relaxed text-slate-300">{ABOUT}</p>
                    <div class="mt-8 flex flex-wrap gap-3">
                        <span class="rounded-full border border-cyan-400/30 bg-cyan-400/10 px-3 py-1 text-xs font-medium text-cyan-300">
                            "Caltech CS '22"
                        </span>
                        <span class="rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs font-medium text-slate-300">
                            "GPU & HPC"
                        </span>
                        <span class="rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs font-medium text-slate-300">
                            "Rust & Systems"
                        </span>
                        <span class="rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs font-medium text-slate-300">
                            "Photography"
                        </span>
                    </div>
                </div>
                <div class="order-1 mx-auto w-full max-w-sm lg:order-2 lg:max-w-md">
                    <img
                        src=ABOUT_PHOTO
                        alt="Tyler Port enjoying a traditional Japanese meal"
                        class="h-auto w-full rounded-2xl border border-white/10 shadow-xl"
                        loading="lazy"
                    />
                </div>
            </div>
        </Section>
    }
}

#[component]
pub fn Expertise() -> impl IntoView {
    view! {
        <Section id="expertise" eyebrow="Where I shine" title="What I work with best">
            <div class="grid gap-8 sm:grid-cols-2">
                {EXPERTISE
                    .iter()
                    .map(|e| {
                        view! {
                            <div class="overflow-hidden rounded-2xl border border-white/10 bg-white/[0.02] transition hover:border-cyan-400/40 hover:bg-white/[0.04]">
                                <div class="flex h-44 items-center justify-center border-b border-white/5 bg-white/[0.03] p-6">
                                    <img
                                        src=e.image
                                        alt=e.image_alt
                                        class="max-h-full max-w-full object-contain"
                                        loading="lazy"
                                    />
                                </div>
                                <div class="p-6">
                                    <h3 class="text-lg font-semibold text-white">{e.title}</h3>
                                    <p class="mt-2 text-sm leading-relaxed text-slate-400">
                                        {e.blurb}
                                    </p>
                                </div>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
        </Section>
    }
}

#[component]
pub fn Services() -> impl IntoView {
    view! {
        <Section id="services" eyebrow="What I do" title="Services">
            <div class="grid gap-6 sm:grid-cols-2">
                {SERVICES
                    .iter()
                    .map(|s| {
                        view! {
                            <div class="group rounded-2xl border border-white/10 bg-white/[0.02] p-6 transition hover:border-cyan-400/40 hover:bg-white/[0.04]">
                                <div class="mb-4 flex h-11 w-11 items-center justify-center rounded-xl bg-cyan-400/10 text-xl text-cyan-300">
                                    {s.icon}
                                </div>
                                <h3 class="text-lg font-semibold text-white">{s.title}</h3>
                                <p class="mt-2 text-sm leading-relaxed text-slate-400">
                                    {s.blurb}
                                </p>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
        </Section>
    }
}

#[component]
pub fn Projects() -> impl IntoView {
    view! {
        <Section id="projects" eyebrow="What I'm building" title="Projects">
            <div class="space-y-6">
                {PROJECTS
                    .iter()
                    .map(|p| {
                        view! {
                            <article class="group rounded-2xl border border-white/10 bg-white/[0.02] p-6 transition hover:border-cyan-400/40 hover:bg-white/[0.04]">
                                <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                                    <div class="flex items-center gap-3">
                                        {p.icon.map(|icon_src| view! {
                                            <DabneyCrestBadge size=CrestSize::Md src=icon_src decorative=true />
                                        })}
                                        <h3 class="text-lg font-semibold text-white">{p.name}</h3>
                                    </div>
                                    <div class="flex flex-wrap items-baseline gap-4">
                                        {p.demo_href.map(|demo| {
                                            view! {
                                                <a
                                                    href=demo
                                                    target="_blank"
                                                    rel="noopener"
                                                    on:click=move |_ev| {
                                                        #[cfg(any(feature = "csr", feature = "hydrate"))]
                                                        if open_site_or_external(demo) {
                                                            _ev.prevent_default();
                                                        }
                                                    }
                                                    class="text-sm font-semibold text-cyan-300 transition hover:text-cyan-200"
                                                >
                                                    "Live Demo →"
                                                </a>
                                            }
                                        })}
                                        <a
                                            href=p.href
                                            target="_blank"
                                            rel="noopener"
                                            class="text-sm font-medium text-cyan-300 transition hover:text-cyan-200"
                                        >
                                            {if p.href.contains("github.com") {
                                                "GitHub →"
                                            } else {
                                                "Overview →"
                                            }}
                                        </a>
                                    </div>
                                </div>
                                <p class="mt-3 text-sm leading-relaxed text-slate-400">
                                    {p.blurb}
                                </p>
                                <ul class="mt-4 flex flex-wrap gap-2">
                                    {p.tags
                                        .iter()
                                        .map(|tag| {
                                            view! {
                                                <li class="rounded-lg bg-white/5 px-2.5 py-1 text-xs text-slate-300">
                                                    {*tag}
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </article>
                        }
                    })
                    .collect_view()}
            </div>
        </Section>
    }
}

#[component]
pub fn Experience() -> impl IntoView {
    view! {
        <Section id="experience" eyebrow="Track record" title="Experience">
            <ol class="relative space-y-10 border-s border-white/10 ps-6">
                {EXPERIENCE
                    .iter()
                    .map(|r| {
                        view! {
                            <li class="relative">
                                <span class="absolute -start-[31px] top-1.5 h-3 w-3 rounded-full border-2 border-cyan-400 bg-slate-950"></span>
                                <div class="flex flex-wrap items-baseline justify-between gap-x-4">
                                    <h3 class="text-lg font-semibold text-white">
                                        {r.company}
                                        <span class="text-slate-500">" · "</span>
                                        <span class="text-slate-400">{r.location}</span>
                                    </h3>
                                    <span class="text-sm font-medium text-cyan-300">
                                        {r.period}
                                    </span>
                                </div>
                                <p class="mt-0.5 text-sm font-medium text-slate-300">{r.title}</p>
                                <ul class="mt-3 space-y-2">
                                    {r.points
                                        .iter()
                                        .map(|p| {
                                            view! {
                                                <li class="flex gap-3 text-sm leading-relaxed text-slate-400">
                                                    <span class="mt-2 h-1 w-1 shrink-0 rounded-full bg-cyan-400"></span>
                                                    <span>{*p}</span>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </li>
                        }
                    })
                    .collect_view()}
            </ol>
        </Section>
    }
}

#[component]
pub fn Skills() -> impl IntoView {
    view! {
        <Section id="skills" eyebrow="Toolbox" title="Skills">
            <div class="grid gap-6 sm:grid-cols-3">
                {SKILLS
                    .iter()
                    .map(|g| {
                        view! {
                            <div class="rounded-2xl border border-white/10 bg-white/[0.02] p-6">
                                <h3 class="mb-4 text-sm font-semibold uppercase tracking-widest text-cyan-300">
                                    {g.label}
                                </h3>
                                <ul class="flex flex-wrap gap-2">
                                    {g.items
                                        .iter()
                                        .map(|item| {
                                            view! {
                                                <li class="rounded-lg bg-white/5 px-2.5 py-1 text-xs text-slate-300">
                                                    {*item}
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </div>
                        }
                    })
                    .collect_view()}
            </div>
        </Section>
    }
}

#[component]
pub fn Contact() -> impl IntoView {
    let mailto = format!("mailto:{EMAIL}");
    view! {
        <Section id="contact" eyebrow="Get in touch" title="Let's build something">
            <div class="rounded-2xl border border-white/10 bg-gradient-to-br from-cyan-500/10 to-transparent p-8 sm:p-10">
                <p class="max-w-2xl text-lg leading-relaxed text-slate-300">
                    "Have a project that needs systems expertise, GPU performance, or a "
                    "full-stack build? I take on freelance and contract work - let's talk."
                </p>
                <div class="mt-8 flex flex-wrap gap-4">
                    <a
                        href=mailto
                        class="rounded-full bg-cyan-500 px-6 py-3 font-semibold text-slate-950 transition hover:bg-cyan-400"
                    >
                        {EMAIL}
                    </a>
                    <a
                        href=GITHUB
                        target="_blank"
                        rel="noopener"
                        class="rounded-full border border-white/15 px-6 py-3 font-semibold text-white transition hover:border-white/40 hover:bg-white/5"
                    >
                        "GitHub"
                    </a>
                    <a
                        href=LINKEDIN
                        target="_blank"
                        rel="noopener"
                        class="rounded-full border border-white/15 px-6 py-3 font-semibold text-white transition hover:border-white/40 hover:bg-white/5"
                    >
                        "LinkedIn"
                    </a>
                </div>
            </div>
        </Section>
    }
}

#[component]
pub fn Footer() -> impl IntoView {
    let app_mode = use_context::<AppShellMode>().unwrap_or(AppShellMode::Website);
    if app_mode == AppShellMode::ClinicalDemoApp {
        return view! { <DemoAppBottomNav /> }.into_any();
    }

    let locale = use_locale();

    view! {
        <footer class="border-t border-white/5 px-6 py-10">
            <div class="mx-auto flex max-w-5xl flex-col items-center gap-2 text-center text-sm text-slate-400">
                <div class="flex flex-col items-center gap-2 sm:flex-row sm:justify-between sm:gap-4 w-full">
                    <span class="inline-flex shrink-0 items-center gap-2 whitespace-nowrap">
                        <DabneyCrestBadge size=CrestSize::Xs decorative=true />
                        <span>"© 2026 Tyler Port · dabney.moe"</span>
                    </span>
                    <span class="flex flex-wrap items-center justify-center gap-x-3 gap-y-1">
                        <A href="/privacy" attr:class="hover:text-slate-300">
                            {move || t(locale.get(), Msg::FooterPrivacy)}
                        </A>
                        <span class="text-slate-700">"·"</span>
                        <A href="/community-policy" attr:class="hover:text-slate-300">
                            {move || t(locale.get(), Msg::FooterCommunityPolicy)}
                        </A>
                        <span class="text-slate-700">"·"</span>
                        <A href="/clinical" attr:class="hover:text-slate-300">
                            {move || t(locale.get(), Msg::ToolClinicalSuite)}
                        </A>
                        <span class="text-slate-700">"·"</span>
                        <A href="/ownership" attr:class="hover:text-slate-300">
                            {move || t(locale.get(), Msg::FooterCodeOwnership)}
                        </A>
                        <span class="text-slate-700">"·"</span>
                        <OpenConsentButton />
                    </span>
                </div>
                <p class="text-xs text-slate-400">{move || t(locale.get(), Msg::FooterBuiltWith)}</p>
            </div>
        </footer>
    }
    .into_any()
}

#[component]
fn DemoAppBottomNav() -> impl IntoView {
    let locale = use_locale();
    let location = use_location();
    let personal_mode = RwSignal::new(false);
    Effect::new(move |_| {
        #[cfg(any(feature = "csr", feature = "hydrate"))]
        {
            crate::health_bridge::probe_personal_health_bridge(move |_| {
                personal_mode.set(true);
            });
        }
    });
    let is_recovery_query = move || {
        let search = location.search.get();
        search
            .trim_start_matches('?')
            .split('&')
            .any(|pair| pair == "tab=recovery")
    };
    let is_active = move |target: &'static str| -> bool {
        let current = location.pathname.get();
        let trimmed = current.trim_end_matches('/');
        let normalized = if trimmed.is_empty() { "/" } else { trimmed };
        match target {
            "/" => normalized == "/" || normalized == "/clinical/patient",
            "/clinical/diabetes" => normalized == "/clinical/diabetes" || normalized == "/diabetes",
            "/mental-health" => normalized == "/mental-health" && !is_recovery_query(),
            "/mental-health?tab=recovery" => {
                (normalized == "/mental-health" && is_recovery_query())
                    || normalized == "/tools/recovery"
            }
            other => normalized == other,
        }
    };
    let tab_cls = move |target: &'static str| -> &'static str {
        if is_active(target) {
            "flex min-h-[48px] min-w-0 flex-1 flex-col items-center justify-center gap-0.5 rounded-xl bg-emerald-500/15 px-1 py-1.5 text-[10px] font-semibold text-emerald-300 transition"
        } else {
            "flex min-h-[48px] min-w-0 flex-1 flex-col items-center justify-center gap-0.5 rounded-xl px-1 py-1.5 text-[10px] font-medium text-slate-400 transition hover:bg-white/5 hover:text-white"
        }
    };

    let open_web = move |ev: leptos::ev::MouseEvent| {
        if open_site_or_external("/clinical") {
            ev.prevent_default();
        }
    };

    view! {
        <div class="print-hide print:hidden mx-auto max-w-4xl px-4 pb-28 pt-2 text-center text-[11px] text-slate-400 sm:px-6">
            <p>
                {move || {
                    let loc = locale.get();
                    if personal_mode.get() {
                        format!("Dabney.moe · {} · ", t(loc, Msg::OnDeviceOnlyBadge))
                    } else {
                        format!("Dabney.moe · {} · ", t(loc, Msg::SyntheticDemoNotice))
                    }
                }}
                <a
                    href="https://dabney.moe/clinical"
                    target="_blank"
                    rel="noopener noreferrer"
                    on:click=open_web
                    class="text-cyan-400 underline hover:text-cyan-300"
                >
                    "dabney.moe"
                </a>
                " · "
                <A href="/privacy" attr:class="text-cyan-400 underline hover:text-cyan-300">
                    {move || t(locale.get(), Msg::FooterPrivacy)}
                </A>
            </p>
        </div>
        <nav
            data-demo-app-bottom-nav="true"
            aria-label=move || t(locale.get(), Msg::SuiteAriaLabel)
            class="print-hide print:hidden fixed inset-x-0 bottom-0 z-50 border-t border-white/10 bg-slate-950/95 px-1.5 pt-1.5 pb-[calc(0.5rem+env(safe-area-inset-bottom))] backdrop-blur"
        >
            <div class="mx-auto flex max-w-4xl items-center gap-0.5">
                <A
                    href="/"
                    attr:class=move || tab_cls("/")
                    attr:aria-current=move || is_active("/").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuitePatient)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" />
                        <circle cx="12" cy="7" r="4" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuitePatient)}</span>
                </A>
                <A
                    href="/clinical/diabetes"
                    attr:class=move || tab_cls("/clinical/diabetes")
                    attr:aria-current=move || is_active("/clinical/diabetes").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuiteDiabetes)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <path d="M12 2.69l5.66 5.66a8 8 0 1 1-11.31 0z" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuiteDiabetes)}</span>
                </A>
                <A
                    href="/mental-health"
                    attr:class=move || tab_cls("/mental-health")
                    attr:aria-current=move || is_active("/mental-health").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuiteMentalHealth)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuiteMentalHealth)}</span>
                </A>
                <A
                    href="/mental-health?tab=recovery"
                    attr:class=move || tab_cls("/mental-health?tab=recovery")
                    attr:aria-current=move || is_active("/mental-health?tab=recovery").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuiteRecoveryFinder)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <path d="M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z" />
                        <circle cx="12" cy="10" r="3" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuiteRecoveryFinder)}</span>
                </A>
                <A
                    href="/clinical/physician"
                    attr:class=move || tab_cls("/clinical/physician")
                    attr:aria-current=move || is_active("/clinical/physician").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuitePhysician)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <path d="M11 2v2" />
                        <path d="M5 2v2" />
                        <path d="M5 3H4a2 2 0 0 0-2 2v4a6 6 0 0 0 12 0V5a2 2 0 0 0-2-2h-1" />
                        <path d="M8 15a6 6 0 0 0 12 0v-3" />
                        <circle cx="20" cy="10" r="2" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuitePhysician)}</span>
                </A>
                <A
                    href="/clinical"
                    attr:class=move || tab_cls("/clinical")
                    attr:aria-current=move || is_active("/clinical").then_some("page")
                    attr:title=move || t(locale.get(), Msg::SuiteOverview)
                >
                    <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="h-4 w-4 shrink-0">
                        <rect width="7" height="7" x="3" y="3" rx="1" />
                        <rect width="7" height="7" x="14" y="3" rx="1" />
                        <rect width="7" height="7" x="14" y="14" rx="1" />
                        <rect width="7" height="7" x="3" y="14" rx="1" />
                    </svg>
                    <span class="max-w-full truncate">{move || t(locale.get(), Msg::SuiteOverview)}</span>
                </A>
            </div>
        </nav>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod render_tests {
    // `super::*` re-exports the section components, the contact constants,
    // the data tables, and the leptos prelude already imported above.
    use super::*;

    /// Render a component to an HTML string inside a fresh reactive owner,
    /// matching how the SSR server materializes the same components. The
    /// common HTML entities are decoded back so assertions can compare
    /// against the original (unescaped) source text.
    fn render(view: impl RenderHtml + 'static) -> String {
        let owner = Owner::new();
        let html = owner.with(|| view.to_html());
        drop(owner);
        // Decode `&amp;` last so already-decoded ampersands aren't re-expanded.
        html.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#x27;", "'")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    #[test]
    fn about_renders_copy_and_photo() {
        let html = render(view! { <About /> });
        assert!(html.contains(ABOUT), "about missing copy");
        assert!(
            html.contains(ABOUT_PHOTO),
            "about missing photo: {}",
            ABOUT_PHOTO
        );
    }

    #[test]
    fn expertise_renders_every_area() {
        let html = render(view! { <Expertise /> });
        for e in EXPERTISE {
            assert!(
                html.contains(e.title),
                "expertise missing title: {}",
                e.title
            );
            assert!(
                html.contains(e.image),
                "expertise missing image: {}",
                e.title
            );
        }
    }

    #[test]
    fn hero_renders_profile_photo() {
        let html = render(view! { <Hero /> });
        assert!(
            html.contains(PROFILE_PHOTO),
            "hero missing profile photo: {}",
            PROFILE_PHOTO
        );
    }

    #[test]
    fn hero_renders_tagline_and_summary() {
        let html = render(view! { <Hero /> });
        assert!(html.contains("Tyler Alamo Port"), "hero missing name");
        assert!(html.contains(TAGLINE), "hero missing tagline");
        assert!(html.contains(SUMMARY), "hero missing summary");
    }

    #[test]
    fn services_render_every_entry() {
        let html = render(view! { <Services /> });
        for s in SERVICES {
            assert!(
                html.contains(s.title),
                "services missing title: {}",
                s.title
            );
        }
    }

    #[test]
    fn projects_render_every_entry() {
        let html = render(view! { <Projects /> });
        for p in PROJECTS {
            assert!(html.contains(p.name), "projects missing name: {}", p.name);
            assert!(html.contains(p.href), "projects missing href: {}", p.name);
            if let Some(demo) = p.demo_href {
                assert!(
                    html.contains(demo),
                    "projects missing demo_href: {}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn footer_omits_third_party_icon_credit() {
        let owner = Owner::new();
        let html = owner.with(|| {
            crate::consent::provide_consent_context();
            provide_context(leptos_router::location::RequestUrl::new("/"));
            view! {
                <leptos_router::components::Router>
                    <Footer />
                </leptos_router::components::Router>
            }
            .to_html()
        });
        drop(owner);
        assert!(html.contains("Tyler Port"));
        let removed_credit = ["hoyo", "verse"].concat();
        assert!(
            !html.to_ascii_lowercase().contains(&removed_credit),
            "footer must not contain third-party icon credit"
        );
    }

    #[test]
    fn experience_renders_every_role() {
        let html = render(view! { <Experience /> });
        for r in EXPERIENCE {
            assert!(
                html.contains(r.company),
                "experience missing company: {}",
                r.company
            );
        }
    }

    #[test]
    fn skills_render_every_group() {
        let html = render(view! { <Skills /> });
        for g in SKILLS {
            assert!(html.contains(g.label), "skills missing group: {}", g.label);
        }
    }

    #[test]
    fn contact_renders_links() {
        let html = render(view! { <Contact /> });
        assert!(html.contains(EMAIL), "contact missing email");
        assert!(html.contains(GITHUB), "contact missing github link");
        assert!(html.contains(LINKEDIN), "contact missing linkedin link");
    }

    #[test]
    fn navbar_and_demo_top_bar_render_language_switcher() {
        let owner = Owner::new();
        let web_html = owner.with(|| {
            provide_context(leptos_router::location::RequestUrl::new("/"));
            view! {
                <leptos_router::components::Router>
                    <NavBar />
                </leptos_router::components::Router>
            }
            .to_html()
        });
        drop(owner);
        assert!(web_html.contains("Hire me"));
        assert!(web_html.contains("Español"));
        assert!(web_html.contains("العربية"));
        assert!(web_html.contains("lang=\"ar\""));

        let owner = Owner::new();
        let app_html = owner.with(|| {
            provide_context(AppShellMode::ClinicalDemoApp);
            provide_context(leptos_router::location::RequestUrl::new("/"));
            view! {
                <leptos_router::components::Router>
                    <NavBar />
                </leptos_router::components::Router>
            }
            .to_html()
        });
        drop(owner);
        assert!(app_html.contains("Zero-PHI Demo"));
        assert!(app_html.contains("Español"));
        assert!(app_html.contains("العربية"));
        assert!(!app_html.contains("Hire me"));
    }
}

/// Shared section wrapper: consistent spacing, eyebrow label, and heading.
#[component]
fn Section(
    id: &'static str,
    eyebrow: &'static str,
    title: &'static str,
    children: Children,
) -> impl IntoView {
    view! {
        <section id=id class="scroll-mt-20 border-b border-white/5 px-6 py-20">
            <div class="mx-auto max-w-5xl">
                <p class="mb-2 text-sm font-semibold uppercase tracking-widest text-cyan-400">
                    {eyebrow}
                </p>
                <h2 class="mb-10 text-3xl font-bold tracking-tight text-white sm:text-4xl">
                    {title}
                </h2>
                {children()}
            </div>
        </section>
    }
}

#[cfg(test)]
mod nav_menu_tests {
    use super::OpenNavMenu;

    #[test]
    fn opening_one_menu_closes_the_other() {
        let open = OpenNavMenu::None.toggled(OpenNavMenu::Commissions);
        assert_eq!(open, OpenNavMenu::Commissions);
        let open = open.toggled(OpenNavMenu::Tools);
        assert_eq!(open, OpenNavMenu::Tools);
        assert_eq!(open.toggled(OpenNavMenu::Tools), OpenNavMenu::None);
    }
}

#[cfg(all(test, feature = "ssr"))]
mod nav_render_tests {
    use super::*;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    #[test]
    fn open_dropdown_exposes_links_as_menuitems_and_keeps_the_other_closed() {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_context(RequestUrl::new("/"));
            let open = RwSignal::new(OpenNavMenu::Tools);
            view! {
                <Router>
                    <CommissionsMenu open=open />
                    <ToolsMenu open=open />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        assert_eq!(html.matches(r#"role="menu""#).count(), 1);
        assert_eq!(
            html.matches(r#"role="menuitem""#).count(),
            crate::tools::TOOLS_LINKS.len()
        );
        // The role sits on the link itself, never on an inner element.
        for link in crate::tools::TOOLS_LINKS {
            let anchor = html
                .split("<a ")
                .find(|tag| tag.contains(&format!(r#"href="{}""#, link.href)))
                .unwrap_or_else(|| panic!("missing link {}", link.href));
            let open_tag = anchor.split('>').next().unwrap();
            assert!(open_tag.contains(r#"role="menuitem""#), "{open_tag}");
        }
        assert!(!html.contains("<span role=\"menuitem\""));
        assert!(!html.contains("/commissions/lapidary"));
        assert!(html.contains(r#"aria-expanded="true""#));
        assert!(html.contains(r#"aria-expanded="false""#));
        assert!(html.contains(r#"id="nav-trigger-commissions""#));
        assert!(html.contains(r#"id="nav-trigger-tools""#));
    }

    #[test]
    fn tools_menu_uses_uniform_item_colors_in_desktop_and_mobile() {
        let owner = Owner::new();
        let desktop_html = owner.with(|| {
            provide_context(RequestUrl::new("/"));
            let open = RwSignal::new(OpenNavMenu::Tools);
            view! {
                <Router>
                    <ToolsMenu open=open />
                </Router>
            }
            .to_html()
        });
        drop(owner);

        // No disparate emerald accent text color on any Tools menu link, and modern midnight glass surface.
        assert!(
            !desktop_html.contains("text-emerald-"),
            "desktop Tools dropdown must not use disparate emerald accent classes"
        );
        assert!(
            desktop_html.contains("bg-slate-950/95") && desktop_html.contains("sm:grid-cols-2"),
            "desktop Tools dropdown must use modern midnight glass 2-column split"
        );
        assert!(
            desktop_html.contains(r#"href="/demo""#),
            "desktop Tools dropdown must link to /demo"
        );
        assert!(
            desktop_html.contains("Android App (Free Download)"),
            "desktop Tools dropdown must use plain-English Android label"
        );
        assert!(
            desktop_html.contains("Patient &amp; Personal Health")
                || desktop_html.contains("Patient & Personal Health")
        );
        assert!(
            desktop_html.contains("Clinicians &amp; Platform")
                || desktop_html.contains("Clinicians & Platform")
        );
        assert!(
            desktop_html.contains("Utilities &amp; Research")
                || desktop_html.contains("Utilities & Research")
        );

        for link in crate::tools::TOOLS_LINKS {
            let anchor = desktop_html
                .split("<a ")
                .find(|tag| tag.contains(&format!(r#"href="{}""#, link.href)))
                .unwrap_or_else(|| panic!("missing desktop link {}", link.href));
            let open_tag = anchor.split('>').next().unwrap();
            assert!(
                open_tag.contains("text-slate-200")
                    && open_tag.contains("hover:bg-white/[0.06]")
                    && open_tag.contains("hover:text-white"),
                "desktop item {} missing uniform styling: {open_tag}",
                link.href
            );
        }

        let owner = Owner::new();
        let mobile_html = owner.with(|| {
            provide_context(RequestUrl::new("/"));
            let mobile_open = RwSignal::new(true);
            view! {
                <Router>
                    <MobileNavGroup
                        heading="Tools"
                        heading_msg=Msg::NavTools
                        links=crate::tools::TOOLS_LINKS
                        mobile_open=mobile_open
                    />
                </Router>
            }
            .to_html()
        });
        drop(owner);

        assert!(
            !mobile_html.contains("text-emerald-"),
            "mobile Tools drawer must not use disparate emerald accent classes"
        );
        for link in crate::tools::TOOLS_LINKS {
            let anchor = mobile_html
                .split("<a ")
                .find(|tag| tag.contains(&format!(r#"href="{}""#, link.href)))
                .unwrap_or_else(|| panic!("missing mobile link {}", link.href));
            let open_tag = anchor.split('>').next().unwrap();
            assert!(
                open_tag.contains("text-slate-200")
                    && open_tag.contains("hover:bg-white/[0.06]")
                    && open_tag.contains("hover:text-white"),
                "mobile item {} missing uniform styling: {open_tag}",
                link.href
            );
        }
    }

    #[test]
    fn app_icon_crest_renders_in_navbar_hero_projects_and_footer() {
        let owner = Owner::new();
        let html = owner.with(|| {
            provide_context(RequestUrl::new("/"));
            crate::consent::provide_consent_context();
            view! {
                <Router>
                    <NavBar />
                    <Hero />
                    <Projects />
                    <Footer />
                </Router>
            }
            .to_html()
        });
        drop(owner);
        // Crest app icon appears in NavBar, Hero showcase pill, Dabney.moe project card, and Footer.
        assert!(
            html.matches(DABNEY_APP_ICON).count() >= 4,
            "expected app icon in NavBar, Hero, Projects, and Footer"
        );
        assert!(
            html.contains("Clinical Workspace &amp; Agentic Demo")
                || html.contains("Clinical Workspace & Agentic Demo")
        );
    }
}
