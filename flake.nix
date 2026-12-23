{
  description = "Build native interfaces and desktop services";
  inputs = {
    nixpkgs.url = "https://flakehub.com/f/NixOS/nixpkgs/0.2611";
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };
  outputs = {
    nixpkgs,
    git-hooks,
    ...
  }: let
    each = nixpkgs.lib.genAttrs ["x86_64-linux" "aarch64-linux"];
    project = system: let
      pkgs = nixpkgs.legacyPackages.${system};
      hooks = git-hooks.lib.${system}.run {
        src = ./.;
        package = pkgs.prek;
        hooks = {
          alejandra.enable = true;
          statix.enable = true;
          deadnix.enable = true;
          check-merge-conflicts.enable = true;
        };
      };
      core = pkgs.rustPlatform.buildRustPackage {
        pname = "anti-webui-core";
        version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
        src = ./.;
        cargoLock = {
          lockFile = ./Cargo.lock;
          allowBuiltinFetchGit = true;
        };
        cargoBuildFlags = ["-p" "anti-webui-core"];
        cargoTestFlags = ["-p" "anti-webui-core" "--lib"];
        nativeBuildInputs = [pkgs.pkg-config];
        buildInputs = [pkgs.fontconfig];
      };
    in {
      checks = {
        inherit core;
        pre-commit = hooks;
      };
      shell = pkgs.mkShell {
        inputsFrom = [core];
        packages = hooks.enabledPackages ++ (with pkgs; [rustc cargo rustfmt clippy wayland libxkbcommon libxcb]);
        inherit (hooks) shellHook;
      };
    };
  in {
    checks = each (system: (project system).checks);
    devShells = each (system: {default = (project system).shell;});
    formatter = each (system: nixpkgs.legacyPackages.${system}.alejandra);
  };
}
