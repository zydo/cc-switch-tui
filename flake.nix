{
  description = "Nix packaging for cc-switch-tui";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      cargoManifest = builtins.fromTOML (builtins.readFile ./src-tauri/Cargo.toml);
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system:
          f system (import nixpkgs {
            inherit system;
            # MITNC is non-free. Limit the exception to this flake's own package.
            config.allowUnfreePredicate = pkg: nixpkgs.lib.getName pkg == cargoManifest.package.name;
          }));
    in
    {
      packages = forAllSystems (system: pkgs:
        let
          cc_switch_cli = pkgs.rustPlatform.buildRustPackage {
            pname = cargoManifest.package.name;
            version = cargoManifest.package.version;

            src = pkgs.lib.cleanSourceWith {
              src = ./.;
              filter = path: type:
                pkgs.lib.cleanSourceFilter path type
                && builtins.baseNameOf path != ".release-keys";
            };

            cargoRoot = "src-tauri";
            buildAndTestSubdir = "src-tauri";
            cargoLock = {
              lockFile = ./src-tauri/Cargo.lock;
            };

            # The upstream repository owns the Rust test suite. The flake package is
            # intended to build and install the CLI on NixOS without depending on
            # host-specific assistant CLIs or live config fixtures during checkPhase.
            doCheck = false;
            postInstall = ''
              install -Dm644 ${./LICENSE} "$out/share/doc/cc-switch-tui/LICENSE"
            '';

            meta = with pkgs.lib; {
              description = "CLI and TUI for managing coding assistant providers, prompts, skills, and MCP servers";
              homepage = "https://github.com/zydo/cc-switch-tui";
              license = [
                licenses.mit
                {
                  shortName = "MITNC-1.0";
                  fullName = "MIT + NO CLAUDE License";
                  url = "https://github.com/zydo/cc-switch-tui/blob/main/LICENSE";
                  free = false;
                  redistributable = true;
                }
              ];
              mainProgram = "cc-switch-tui";
              platforms = platforms.unix;
            };
          };
        in
        {
          cc-switch-tui = cc_switch_cli;
          default = cc_switch_cli;
        });
    };
}
