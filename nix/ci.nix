# Single source of truth for the CI gate: format, lint, and test each crate with
# the right (mutually exclusive) Leptos feature set. Run it locally with
# `nix run .#ci`; GitHub Actions runs the very same script.
{ pkgs
, rustToolchain
, baseTools
, tauriDeps
, pkgConfigPath
, ldLibraryPath
,
}:
pkgs.writeShellApplication {
  name = "ci";
  runtimeInputs = [ rustToolchain pkgs.git ] ++ baseTools ++ tauriDeps;
  text = ''
    export PKG_CONFIG_PATH="${pkgConfigPath}"
    export LD_LIBRARY_PATH="${ldLibraryPath}"

    echo "==> nixpkgs-fmt (--check)"
    nixpkgs-fmt --check flake.nix nix/

    echo "==> rustfmt (--check)"
    cargo fmt --all --check
    (cd applets/portfolio && cargo fmt --all --check)
    (cd applets/recovery && cargo fmt --all --check)
    (cd applets/curie && cargo fmt --all --check)
    (cd applets/voice-lab && cargo fmt --all --check)
    (cd applets/forge && cargo fmt --all --check)
    (cd applets/vtuber && cargo fmt --all --check)
    (cd applets/vtuber/crates/vtuber-studio && cargo fmt --all --check)

    echo "==> cargo-deny (advisories, bans, licenses, sources)"
    cargo deny --all-features check advisories bans licenses sources

    echo "==> clippy: ui-core, ui (ssr)"
    cargo clippy -p ui-core -p ui --features ssr -- -D warnings
    echo "==> clippy: web (ssr)"
    cargo clippy -p web --features ssr -- -D warnings
    echo "==> clippy: tauri-ui (csr, wasm32)"
    cargo clippy -p tauri-ui --target wasm32-unknown-unknown -- -D warnings
    echo "==> clippy: dabney-app"
    cargo clippy -p dabney-app -- -D warnings
    echo "==> clippy: icon-gen, site-cli"
    cargo clippy -p icon-gen -- -D warnings
    cargo clippy -p site-cli --all-targets -- -D warnings

    echo "==> test: ui-core, ui (data + ssr render)"
    cargo test -p ui-core -p ui --features ssr
    echo "==> test: web (ssr route list)"
    cargo test -p web --features ssr
    echo "==> test: site-cli (ci-scope, update-ownership, skillscan)"
    cargo test -p site-cli
    echo "==> test: dabney-app (tauri context)"
    cargo test -p dabney-app

    echo "==> clippy & test: applets/portfolio"
    (
      cd applets/portfolio
      cargo clippy --all-targets -- -D warnings
      cargo test -p portfolio-core
      cargo test -p portfolio-cli
      cargo test -p portfolio-ui --features ssr
    )

    echo "==> clippy & test: applets/recovery"
    (
      cd applets/recovery
      cargo clippy --all-targets -- -D warnings
      cargo clippy -p recovery-index --features cli -- -D warnings
      cargo clippy -p recovery-index --target wasm32-unknown-unknown -- -D warnings
      cargo test -p recovery-index --features cli
      cargo test -p recovery-cli
      cargo test -p recovery-ui --features ssr
    )

    echo "==> clippy & test: applets/curie"
    (
      cd applets/curie
      cargo clippy --all-targets -- -D warnings
      cargo clippy -p clinical-workspace --features ssr -- -D warnings
      cargo clippy -p clinical-workspace --target wasm32-unknown-unknown -- -D warnings
      cargo clippy -p ui-cgm -p ui-byok-llm --features ssr -- -D warnings
      cargo test -p clinical-workspace --features ssr
      cargo test -p ui-cgm -p ui-byok-llm --features ssr
      cargo test -p curie-cli
    )

    echo "==> clippy & test: applets/voice-lab"
    (
      cd applets/voice-lab
      cargo clippy --all-targets -- -D warnings
      cargo clippy -p voice-lab-ui --features ssr -- -D warnings
      cargo clippy -p voice-lab-ui --features csr --target wasm32-unknown-unknown -- -D warnings
      cargo test -p voice-lab-core
      cargo test -p voice-lab-cli
      cargo test -p voice-lab-ui --features ssr
    )

    echo "==> clippy & test: applets/forge"
    (
      cd applets/forge
      cargo clippy --all-targets -- -D warnings
      cargo test -p forge-linear-sync
      cargo test -p forge
      cargo test -p forge-cli
    )

    echo "==> clippy & test: applets/vtuber (vtuber-cli)"
    (
      cd applets/vtuber
      cargo clippy --all-targets -- -D warnings
      cargo test -p vtuber-cli
    )

    echo "==> CI checks passed"
  '';
}
