use super::{browser::Ui, *};
use leptos::prelude::*;

pub(super) fn studio(ui: Ui) -> impl IntoView {
    let key = window_event_listener(leptos::ev::keydown, move |event| ui.key(event));
    on_cleanup(move || key.remove());
    view! {
        <header>
          <a class="brand" href="/vtuber" aria-label="Studio overview">
            <svg width="38" height="38" viewBox="0 0 40 40" fill="none" aria-hidden="true">
              <path d="M19 1C20 14 25 19 38 20C25 21 20 26 19 39C18 26 13 21 0 20C13 19 18 14 19 1Z" fill="currentColor"/>
              <path d="M32 1L34 6L39 8L34 10L32 15L30 10L25 8L30 6Z" fill="#f4bfce"/>
              <circle cx="19" cy="20" r="4" fill="#201f2b"/>
            </svg>
            <h1>"Aha "<span>"VTuber Studio"</span></h1>
          </a>
          <div class="toolbar">
            <output id="saved">{ui.saved}</output>
            <button id="undo" disabled=move ||ui.desk.with(|d|d.history.is_empty()) on:click=move |_|ui.undo() title="Undo scene edit (Ctrl+Z)">"↶ Undo"</button>
            <label class="file">"Open project"<input id="project-file" type="file" accept=".json,application/json" on:change=move |e|ui.input(e,"project")/></label>
            <button id="export-project" class="primary" on:click=move |_|ui.export()>"Save JSON"</button>
          </div>
        </header>
        <main class="desk">
          <div class="library stack">{scenes(ui)}{avatars(ui)}{assets(ui)}</div>
          <div class="stage stack">
            <section class="program">
              <div class="row"><h2><span class="led" aria-hidden="true"></span>"Program"</h2>
                <strong id="scene-title">{move ||ui.desk.with(|d|d.project.scene().name.clone())}</strong><output id="rate">"720p"</output></div>
              <canvas id="program" width="1280" height="720" aria-label="Avatar preview"></canvas>
              <div class="readout row"><span id="state" role="status">"Loading renderer..."</span><output id="output-status">"Local preview"</output></div>
            </section>
            {framing(ui)}
            <section>
              <div class="row"><h2>"Tracking"</h2><output id="tracking-status" role="status">"Camera off"</output></div>
              <div id="tracking"></div>
              {range(ui,"smoothing","Extra smoothing",0.,250.,5.)}
            </section>
          </div>
          <div class="inspector stack">
            <section><div id="media"><h2>"Audio input"</h2><p>"Waiting for preview..."</p></div><p role="status" id="media-status"></p></section>
            {layers(ui)}
            <section id="desktop-tools" hidden></section>
          </div>
        </main>
        <footer>
          <span>"Only the program and selected voice enter a take. Camera footage stays off stage."</span>
          <a href="/tools/voice-lab">"Voice Lab"</a><a href="../demo/">"Model-free viewer"</a>
          <a href="./aha/credits.txt">"Aha credits"</a><a href="../demo/NOTICE.txt">"Ayagami notices"</a>
          <a href="./tracking/vendor/NOTICE.txt">"Tracking notices"</a><a href="./media/codec-licenses.txt">"Audio licenses"</a>
        </footer>
    }
}
fn scenes(ui: Ui) -> impl IntoView {
    let full = move || ui.desk.with(|d| d.project.scenes.len() >= MAX_SCENES);
    let add = move |copy: bool| {
        ui.edit(|p, i| {
            if p.scenes.len() >= MAX_SCENES {
                return;
            }
            let scene = if copy {
                let mut scene = p.scene().clone();
                scene.name = format!("{} copy", scene.name.chars().take(35).collect::<String>());
                scene
            } else {
                Scene::new(&format!("Scene {}", p.scenes.len() + 1), Background::Studio)
            };
            p.current = p.scenes.len();
            p.scenes.push(scene);
            *i = 0;
        })
    };
    view! {
      <section>
        <div class="row"><h2>"Scenes"</h2><button id="add-scene" class="small" disabled=full on:click=move |_|add(false)>"+ New"</button></div>
        <div id="scenes" role="group" aria-label="Switch scene">
          {move ||ui.desk.with(|d|d.project.scenes.iter().enumerate().map(|(i,scene)|{
            let active=(i==d.project.current).to_string();
            let swatch=match scene.background {
                Background::Studio=>"linear-gradient(145deg,#303265,#ed9497)",Background::Chroma=>"#00ce69",
                Background::Image=>"linear-gradient(135deg,#70beb9,#656d97)",Background::Transparent=>"repeating-conic-gradient(#333344 0% 25%,#676777 0% 50%) 0 / 10px 10px",
                Background::Solid=>scene.color.as_str(),
            };
            view!{<button aria-pressed=active style=format!("--swatch:{swatch}") on:click=move |_|ui.switch(i)>{scene.name.clone()}{(i<9).then(||view!{<kbd>{i+1}</kbd>})}</button>}
          }).collect_view())}
        </div>
        <label class="row">"Transition"<select id="transition" prop:value=move ||ui.desk.with(|d|if d.project.transition==Transition::Cut{"cut"}else{"fade"})
          on:change=move |e|ui.edit(|p,_|p.transition=if event_target_value(&e)=="cut" {Transition::Cut}else{Transition::Fade})>
          <option value="cut">"Cut"</option><option value="fade">"Fade · 400 ms"</option></select></label>
        <details><summary>"Edit scene"</summary>
          <label>"Scene name"<input id="scene-name" maxlength="40" prop:value=move ||ui.desk.with(|d|d.project.scene().name.clone())
            on:change=move |e|ui.edit(|p,_|{let name=event_target_value(&e);p.scene_mut().name=if name.trim().is_empty(){"Untitled".into()}else{name};})/></label>
          <div class="pair"><button id="duplicate-scene" disabled=full on:click=move |_|add(true)>"Duplicate"</button>
          <button id="remove-scene" disabled=move ||ui.desk.with(|d|d.project.scenes.len()==1) on:click=move |_|ui.edit(|p,i|{
              if p.scenes.len()>1 {p.scenes.remove(p.current);p.current=p.current.min(p.scenes.len()-1);*i=0;}
          })>"Delete"</button></div>
        </details>
      </section>
    }
}
fn avatars(ui: Ui) -> impl IntoView {
    view! {
      <section><h2>"Avatar"</h2>
        <div class="avatars">
          <button id="aha" aria-pressed=move ||(ui.active.get()=="aha").to_string() disabled=move ||!ui.ready.get() on:click=move |_|ui.select(false)><span aria-hidden="true">"A"</span>"Aha · 3D"</button>
          <button id="live" aria-pressed=move ||(ui.active.get()=="live").to_string() disabled=move ||!ui.live.get() on:click=move |_|ui.select(true)><span aria-hidden="true">"2D"</span>"Ayagami · Live2D"</button>
        </div>
        <label class="file wide">"+ Open Live2D ZIP"<input type="file" accept=".zip,application/zip" id="archive" disabled=move ||!ui.can_import.get()||ui.busy.get() on:change=move |e|ui.input(e,"archive")/></label>
        <div id="avatar-tools" on:input=move |e|{
            if event_target::<web_sys::HtmlElement>(&e).id()=="avatar-file" {ui.input(e,"library");}
        } on:change=move |_|ui.save()></div>
      </section>
    }
}
fn assets(ui: Ui) -> impl IntoView {
    let refs = Memo::new(move |_| ui.desk.with(|d| d.project.assets()));
    view! {
      <section id="project-assets">
        <div class="row"><h2>"Project assets"</h2><output id="asset-count">{move ||{
            let keys=refs.get();let n=ui.linked.with(|set|keys.difference(set).count());
            if n>0 {format!("{n} missing")}else{format!("{} linked",keys.len())}
        }}</output></div>
        <p id="project-status" role="status">{ui.status}</p>
        <div id="assets">{move ||refs.get().into_iter().map(|key|{
            let missing=!ui.linked.with(|set|set.contains(&key));
            let label=format!("{} {}…{}",if missing{"Missing"}else{"Save"},&key[7..17],&key[71..]);
            view!{<button disabled=missing title=key.clone() on:click=move |_|ui.export_asset(&key)>{label}</button>}
        }).collect_view()}</div>
        <label class="file wide">"Relink local files"<input type="file" id="relink" multiple accept=".png,.jpg,.jpeg,.webp,.zip,.glb,.vrm" on:change=move |e|ui.input(e,"relink")/></label>
        <small>"JSON saves settings and file hashes only. Save the assets separately and relink them on another device."</small>
      </section>
    }
}
fn framing(ui: Ui) -> impl IntoView {
    let bg = move || ui.desk.with(|d| d.project.scene().background);
    view! {
      <section class="frame">
        <div class="row"><h2>"Framing"</h2><button id="reset-frame" class="small" on:click=move |_|ui.edit(|p,_|{let s=p.scene_mut();s.x=0.;s.y=0.;s.zoom=1.;})>"Reset"</button></div>
        <div class="sliders">{range(ui,"zoom","Zoom",0.35,2.25,0.05)}{range(ui,"pan","Pan",-100.,100.,1.)}{range(ui,"tilt","Tilt",-100.,100.,1.)}</div>
        <div class="pair">
          <label>"Background"<select id="background" prop:value=move ||match bg(){Background::Studio=>"studio",Background::Solid=>"solid",Background::Image=>"image",Background::Chroma=>"chroma",Background::Transparent=>"transparent"}
            on:change=move |e|ui.edit(|p,_|p.scene_mut().background=match event_target_value(&e).as_str(){"solid"=>Background::Solid,"image"=>Background::Image,"chroma"=>Background::Chroma,"transparent"=>Background::Transparent,_=>Background::Studio})>
            <option value="studio">"Moonrise"</option><option value="solid">"Solid color"</option><option value="image">"Local image"</option>
            <option value="chroma">"Chroma green"</option><option value="transparent">"Transparent"</option>
          </select></label>
          <label>"Preview expression"<select id="pose"><option value="">"Follow inputs"</option>
            {POSES.into_iter().map(|(pose,label)|view!{<option value=pose>{label}</option>}).collect_view()}
          </select></label>
        </div>
        <label id="color-row" hidden=move ||bg()!=Background::Solid>"Fill color "<input id="color" type="color" prop:value=move ||ui.desk.with(|d|d.project.scene().color.clone()) on:change=move |e|ui.edit(|p,_|p.scene_mut().color=event_target_value(&e))/></label>
        <label id="image-row" class="file wide" hidden=move ||bg()!=Background::Image>"Choose background image"<input id="background-file" type="file" accept=".png,.jpg,.jpeg,.webp" on:change=move |e|ui.input(e,"background")/></label>
        <small id="alpha-note" hidden=move ||bg()!=Background::Transparent>"Checkerboard shows transparency. Video codecs may flatten alpha. For recording, try chroma green."</small>
        <details><summary>"Expression shortcuts"</summary>
          <small>"Press a letter to toggle a pose, Escape to follow inputs, or 1 to 9 to switch scenes."</small>
          <div id="shortcuts">{POSES.into_iter().map(|(pose,label)|view!{
            <label>{label}<input maxlength="1" placeholder="·" prop:value=move ||ui.desk.with(|d|d.project.hotkeys.get(pose).map(char::to_string).unwrap_or_default())
              on:change=move |e|{let key=event_target_value(&e).to_ascii_lowercase().chars().next();
                ui.desk.update(|d|if let Err(error)=d.shortcut(pose,key){ui.status.set(error.to_string());});ui.save();}/></label>
          }).collect_view()}</div>
        </details>
      </section>
    }
}
fn range(
    ui: Ui,
    id: &'static str,
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
) -> impl IntoView {
    let value = move || {
        ui.desk.with(|d| {
            let s = d.project.scene();
            match id {
                "zoom" => s.zoom,
                "pan" => s.x,
                "tilt" => s.y,
                "smoothing" => d.project.smoothing,
                _ => s.props.get(d.layer).map_or(0., |p| match id {
                    "layer-x" => p.x,
                    "layer-y" => p.y,
                    "scale" => p.scale,
                    "rotation" => p.rotation,
                    _ => p.opacity,
                }),
            }
        })
    };
    view! {
        <label>{label}<output for=id>{move ||{let n=value();match id{
            "smoothing"=>format!("{n} ms"),"rotation"=>format!("{n}°"),"zoom"|"scale"=>format!("{n:.2}×"),"opacity"=>format!("{:.0}%",n*100.),_=>format!("{n}%")
        }}}</output>
        <input id=id type="range" min=min max=max step=step prop:value=value
          on:input=move |e|ui.desk.update(|d|{
            if d.drag!=Some(id){d.checkpoint();d.drag=Some(id);}
            let n=event_target_value(&e).parse::<f64>().unwrap_or(min).clamp(min,max);
            let s=d.project.scene_mut();
            match id {
                "zoom"=>s.zoom=n,"pan"=>s.x=n,"tilt"=>s.y=n,"smoothing"=>d.project.smoothing=n,
                _=>if let Some(p)=s.props.get_mut(d.layer){match id{"layer-x"=>p.x=n,"layer-y"=>p.y=n,"scale"=>p.scale=n,"rotation"=>p.rotation=n,_=>p.opacity=n}},
            }
          }) on:change=move |_|{ui.desk.update(|d|d.drag=None);ui.save();}/></label>
    }
}
fn layers(ui: Ui) -> impl IntoView {
    let n = move || ui.desk.with(|d| d.project.scene().props.len());
    let layer = move || {
        ui.desk
            .with(|d| d.project.scene().props.get(d.layer).cloned())
    };
    let shift = move |up: bool| {
        ui.edit(|p, i| {
            let props = &mut p.scene_mut().props;
            let next = if up { *i + 1 } else { i.saturating_sub(1) };
            if next < props.len() {
                props.swap(*i, next);
                *i = next;
            }
        })
    };
    view! {
      <section>
        <div class="row"><h2>"Image layers"</h2><label class="file small">"+ Add"<input id="add-prop" type="file" disabled=move ||{n()>=MAX_LAYERS} accept=".png,.jpg,.jpeg,.webp" on:change=move |e|ui.input(e,"prop")/></label></div>
        <p id="no-layers" hidden=move ||{n()>0}>"Add a PNG, JPEG or WebP in front of or behind the avatar."</p>
        <div id="layers">{move ||ui.desk.with(|d|d.project.scene().props.iter().enumerate().rev().map(|(i,p)|{
            let label=format!("{} · {}",p.name,if !p.visible{"Hidden"}else if p.behind{"Behind"}else{"Front"});
            view!{<button aria-pressed=(i==d.layer).to_string() on:click=move |_|ui.desk.update(|d|d.layer=i)>{label}</button>}
        }).collect_view())}</div>
        <div id="layer-controls" hidden=move ||n()==0>
          <label>"Layer name"<input id="layer-name" maxlength="50" prop:value=move ||layer().map(|p|p.name).unwrap_or_default()
            on:change=move |e|ui.edit(|p,i|if let Some(l)=p.scene_mut().props.get_mut(*i){let name=event_target_value(&e);l.name=if name.trim().is_empty(){"Layer".into()}else{name};})/></label>
          <div class="pair">
            <label><input id="visible" type="checkbox" prop:checked=move ||layer().is_some_and(|p|p.visible) on:change=move |e|ui.edit(|p,i|p.scene_mut().props[*i].visible=event_target_checked(&e))/>" Visible"</label>
            <label><input id="behind" type="checkbox" prop:checked=move ||layer().is_some_and(|p|p.behind) on:change=move |e|ui.edit(|p,i|p.scene_mut().props[*i].behind=event_target_checked(&e))/>" Behind"</label>
          </div>
          {range(ui,"layer-x","Horizontal",-100.,100.,1.)}{range(ui,"layer-y","Vertical",-100.,100.,1.)}
          {range(ui,"scale","Scale",0.05,2.,0.05)}{range(ui,"rotation","Rotation",-180.,180.,1.)}{range(ui,"opacity","Opacity",0.,1.,0.01)}
          <div class="pair"><button id="raise" disabled=move ||ui.desk.with(|d|d.layer+1>=d.project.scene().props.len()) on:click=move |_|shift(true)>"Move up"</button>
            <button id="lower" disabled=move ||ui.desk.with(|d|d.layer==0) on:click=move |_|shift(false)>"Move down"</button></div>
          <button id="remove-layer" class="wide" on:click=move |_|ui.edit(|p,i|{p.scene_mut().props.remove(*i);})>"Delete layer"</button>
        </div>
      </section>
    }
}
