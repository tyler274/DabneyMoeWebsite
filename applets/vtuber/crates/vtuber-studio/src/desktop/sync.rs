//! Manual desktop sync. No timer, startup fetch, background push or repository
//! path supplied by the renderer. Native previews are single-use capabilities.
use super::{get_project, invoke, load_project, report};
use js_sys::{JSON, Object, Reflect};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Deserialize)]
struct Change {
    path: String,
    before: Option<usize>,
    after: Option<usize>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    message: String,
    remote: Option<String>,
    branch: Option<String>,
    ticket: Option<u32>,
    project: Option<Value>,
    copies: Option<String>,
    #[serde(default)]
    changes: Vec<Change>,
    #[serde(default)]
    conflict: bool,
    #[serde(default)]
    has_folder: bool,
}

fn parse(value: &JsValue) -> Result<String, String> {
    JSON::stringify(value)
        .ok()
        .and_then(|s| s.as_string())
        .ok_or_else(|| "Cannot read project data.".into())
}

fn current() -> Result<Value, String> {
    serde_json::from_str(&parse(&get_project()?)?)
        .map_err(|_| "Open a valid studio project first.".into())
}

async fn send(request: Value) -> Result<Reply, String> {
    let args = Object::new();
    let request = JSON::parse(&request.to_string()).map_err(|_| "Invalid sync request.")?;
    Reflect::set(&args, &"request".into(), &request).map_err(|_| "Cannot prepare sync request.")?;
    let value = invoke("studio_sync", args).await?;
    serde_json::from_str(&parse(&value)?).map_err(|_| "Unexpected sync response.".into())
}

#[derive(Clone, Copy)]
struct Panel {
    busy: RwSignal<bool>,
    target: RwSignal<String>,
    status: RwSignal<String>,
    assets: RwSignal<BTreeSet<String>>,
    licensed: RwSignal<BTreeSet<String>>,
    preview: RwSignal<Option<(bool, Reply)>>,
}

impl Panel {
    fn refresh(self) {
        self.preview.set(None);
        self.licensed.set(BTreeSet::new());
        let assets = get_project().and_then(|value| {
            crate::workspace::project_assets(parse(&value)?.as_bytes()).map_err(|e| e.to_string())
        });
        match assets {
            Ok(paths) => self.assets.set(paths),
            Err(e) => {
                self.assets.set(BTreeSet::new());
                self.status.set(e);
            }
        }
    }

    fn start(self, action: &'static str, resolution: Option<&'static str>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        if action == "choose" {
            // Opening the native picker revokes the previous clone, even on cancel.
            self.target.set(String::new());
            self.licensed.set(BTreeSet::new());
            self.assets.set(BTreeSet::new());
        }
        self.status.set("Working...".into());
        let ticket = self.preview.get_untracked().and_then(|(_, p)| p.ticket);
        self.preview.set(None);
        spawn_local(async move {
            if self.busy.is_disposed() {
                return;
            }
            let result = self.run(action, ticket, resolution).await;
            if self.busy.is_disposed() {
                return;
            }
            self.busy.set(false);
            let message = result.unwrap_or_else(|error| error);
            self.status.set(message.clone());
            report(&message);
        });
    }

    async fn run(
        self,
        action: &str,
        ticket: Option<u32>,
        resolution: Option<&str>,
    ) -> Result<String, String> {
        let mut request = json!({"action":action});
        if !matches!(action, "choose" | "fetch") {
            request["project"] = current()?;
        }
        match action {
            "previewPush" => request["assets"] = json!(self.licensed.get_untracked()),
            "pull" | "push" => request["ticket"] = json!(ticket.ok_or("Preview first.")?),
            _ => (),
        }
        if let Some(choice) = resolution {
            request["resolution"] = json!(choice);
        }
        let mut reply = send(request.clone()).await?;
        if self.busy.is_disposed() {
            return Err("Studio closed.".into());
        }
        if let (Some(remote), Some(branch)) = (&reply.remote, &reply.branch) {
            self.target.set(format!("{remote} · {branch}"));
        }
        if action == "choose" {
            self.refresh();
        }
        if let Some(dir) = &reply.copies {
            reply.message.push_str(&format!(" Conflict copies: {dir}/"));
        }
        if let Some(project) = &reply.project {
            if current()? != request["project"] {
                return Err(format!(
                    "{} The studio changed during sync, so it was not replaced. Reopen the folder copy when ready.",
                    reply.message
                ));
            }
            let value =
                JSON::parse(&project.to_string()).map_err(|_| "Cannot read returned project.")?;
            load_project(value).await?;
            if !self.busy.is_disposed() {
                self.refresh();
            }
        } else if reply.ticket.is_some() {
            self.preview
                .set(Some((action == "previewPush", reply.clone())));
        } else if action == "push" {
            self.refresh();
        }
        Ok(reply.message)
    }

    fn review(self, push: bool, reply: Reply) -> impl IntoView {
        let empty = reply.changes.is_empty();
        let changes = reply
            .changes
            .into_iter()
            .map(|file| {
                let sizes = match (file.before, file.after) {
                    (Some(old), Some(new)) => format!("{old} to {new} bytes"),
                    (None, Some(n)) => format!("Add {n} bytes"),
                    (Some(n), None) => format!("Untrack {n} bytes (kept on disk)"),
                    _ => "No change".into(),
                };
                view! { <li><code>{file.path}</code>" "{sizes}</li> }
            })
            .collect_view();
        view! {
            <div class="sync-review">
                <strong>{if push { "Push preview" } else { "Pull preview" }}</strong>
                <p>{self.target.get()}</p>
                {empty.then_some("No file changes.")}
                <ul>{changes}</ul>
                {if reply.conflict {
                    view! {
                        <p>"Different versions found. Pull saves conflict copies in the clone and preserves local history before switching to the fetched branch. Choose the working project. Local choices still need a separate push."</p>
                        <button type="button" on:click=move |_| self.start("pull",Some("studio"))>"Keep studio"</button>
                        {reply.has_folder.then(|| view! {<button type="button" on:click=move |_| self.start("pull",Some("folder"))>"Keep folder"</button>})}
                        <button type="button" on:click=move |_| self.start("pull",Some("remote"))>"Use remote"</button>
                    }.into_any()
                } else if push {
                    view! {<button type="button" disabled=empty on:click=move |_| self.start("push",None)>"Commit and push"</button>}.into_any()
                } else {
                    view! {<button type="button" on:click=move |_| self.start("pull",None)>"Pull"</button>}.into_any()
                }}
                <button type="button" on:click=move |_| self.preview.set(None)>"Cancel"</button>
            </div>
        }
    }
}

#[component]
pub(super) fn SyncPanel() -> impl IntoView {
    let panel = Panel {
        busy: RwSignal::new(false),
        target: RwSignal::new(String::new()),
        status: RwSignal::new(
            "Choose a dedicated tyler274 GitHub clone. Nothing syncs automatically.".to_owned(),
        ),
        assets: RwSignal::new(BTreeSet::new()),
        licensed: RwSignal::new(BTreeSet::new()),
        preview: RwSignal::new(None),
    };
    view! {
        <section id="studio-sync">
            <h2>"GitHub project"</h2>
            <fieldset disabled=move || panel.busy.get()>
                <button type="button" on:click=move |_| panel.start("choose",None)>"Choose clone"</button>
                <Show when=move || !panel.target.get().is_empty()>
                    <p>{move || panel.target.get()}</p>
                    <button type="button" on:click=move |_| panel.start("open",None)>"Open local project (back up current)"</button>
                    <button type="button" on:click=move |_| panel.start("fetch",None)>"Fetch"</button>
                    <button type="button" on:click=move |_| panel.start("previewPull",None)>"Preview pull"</button>
                    <details>
                        <summary>"Include licensed assets"</summary>
                        <p>"New assets stay private by default. Copy each file to the exact path shown in the clone. Check only files you have permission to publish. Previously published files stay in Git."</p>
                        <button type="button" on:click=move |_| panel.refresh()>"Refresh project assets"</button>
                        {move || panel.assets.get().into_iter().map(|path| {
                            let check = path.clone();
                            let change = path.clone();
                            view! {
                                <label>
                                    <input type="checkbox" prop:checked=move || panel.licensed.with(|set| set.contains(&check))
                                        on:change=move |event| {
                                            panel.preview.set(None);
                                            panel.licensed.update(|set| {
                                                if event_target_checked(&event) { set.insert(change.clone()); } else { set.remove(&change); }
                                            });
                                        }/>
                                    <code>{path}</code>
                                </label>
                            }
                        }).collect_view()}
                    </details>
                    <button type="button" on:click=move |_| panel.start("previewPush",None)>"Preview push"</button>
                    {move || panel.preview.get().map(|(push,reply)| panel.review(push,reply))}
                </Show>
            </fieldset>
            <p role="status">{move || panel.status.get()}</p>
        </section>
    }
}
