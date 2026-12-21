# Deterministic code-ownership metrics generator runnable via
# `nix run .#update-ownership -- [args...]`.
{ pkgs
, crane
, rustToolchain
, src
,
}:
let
  craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;
  cargoVendorDir = craneLib.vendorCargoDeps { inherit src; };
  siteCli = pkgs.stdenv.mkDerivation {
    pname = "site-cli";
    version = "0.1.0";
    inherit src;

    nativeBuildInputs = [ rustToolchain ]
      ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.mold;

    configurePhase = ''
      runHook preConfigure
      export HOME="$TMPDIR"
      export CARGO_HOME="$TMPDIR/.cargo"
      mkdir -p "$CARGO_HOME"
      cp ${cargoVendorDir}/config.toml "$CARGO_HOME/config.toml"
      export CARGO_NET_OFFLINE=true
      runHook postConfigure
    '';

    buildPhase = ''
      runHook preBuild
      cargo build --offline --release -p site-cli --bin site-cli
      runHook postBuild
    '';

    installPhase = ''
      runHook preInstall
      install -Dm755 target/release/site-cli "$out/bin/site-cli"
      runHook postInstall
    '';

    doCheck = false;
  };
in
pkgs.writeShellApplication {
  name = "update-ownership";
  runtimeInputs = [
    pkgs.git
  ];
  text = ''
    exec ${siteCli}/bin/site-cli update-ownership "$@"
  '';
}
