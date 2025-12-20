{
  description = "Mascots - Animated desktop companion that follows your cursor";

  # --- Inputs ---
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";

    # rust-overlay provides up-to-date Rust toolchains
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.flake-utils.follows = "flake-utils";
    };

    # Crane for building Rust projects
    crane = {
      url = "github:ipetkov/crane";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  # --- Outputs ---
  outputs = { self, nixpkgs, rust-overlay, flake-utils, crane, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };
        lib = pkgs.lib;

        # Rust toolchain from rust-toolchain.toml
        toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

        # Crane build system
        craneLib = crane.mkLib pkgs;

        # Build dependencies
        buildInputs = [
          pkgs.pkg-config
          # Wayland
          pkgs.wayland
          pkgs.wayland-protocols
          pkgs.libxkbcommon
          # Vulkan/GPU
          pkgs.vulkan-loader
          pkgs.vulkan-headers
          pkgs.shaderc
          # X11 fallback
          pkgs.xorg.libX11
          pkgs.xorg.libXcursor
          pkgs.xorg.libXrandr
          pkgs.xorg.libXi
          pkgs.xorg.libxcb
        ] ++ lib.optionals pkgs.stdenv.isDarwin [
          pkgs.libiconv
        ];

        envVars = {
          LD_LIBRARY_PATH = lib.makeLibraryPath ([
            pkgs.wayland
            pkgs.libxkbcommon
            pkgs.vulkan-loader
            pkgs.xorg.libX11
            pkgs.xorg.libXcursor
            pkgs.xorg.libXrandr
            pkgs.xorg.libXi
            pkgs.xorg.libxcb
          ]);
          VULKAN_SDK = "${pkgs.vulkan-headers}";
          VK_LAYER_PATH = "${pkgs.vulkan-validation-layers}/share/vulkan/explicit_layer.d";
        };

        commonArgs = {
          src = craneLib.cleanCargoSource (craneLib.path ./.);
          buildInputs = buildInputs;
          nativeBuildInputs = [ pkgs.pkg-config ];
        } // envVars;

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        mascots-pkg = craneLib.buildPackage (commonArgs // {
          cargoArtifacts = cargoArtifacts;
          pname = "mascots";
        });

      in
      {
        # --- Packages ---
        packages = {
          default = mascots-pkg;
          mascots = mascots-pkg;
        };

        # --- Apps ---
        apps = {
          default = flake-utils.lib.mkApp { drv = mascots-pkg; };
          mascots = flake-utils.lib.mkApp { drv = mascots-pkg; };
        };

        # --- Checks ---
        checks = {
          default = craneLib.cargoClippy (commonArgs // {
            cargoArtifacts = cargoArtifacts;
          });
        };

        # --- Development Shell ---
        devShells.default = pkgs.mkShell (envVars // {
          name = "mascots-dev";

          nativeBuildInputs = [
            toolchain
            pkgs.pkg-config
            pkgs.clang
            pkgs.cmake
          ] ++ lib.optionals pkgs.stdenv.isLinux [ pkgs.mold ];

          buildInputs = buildInputs ++ [
            pkgs.tree-sitter
            pkgs.cargo-dist
            pkgs.jq
            pkgs.fd
            pkgs.ripgrep
            pkgs.bat
          ];

          shellHook = ''
            export RUST_SRC_PATH="${toolchain}/lib/rustlib/src/rust/library"
            export RUST_BACKTRACE=1
            export VK_LAYER_PATH="${pkgs.vulkan-validation-layers}/share/vulkan/explicit_layer.d"

            echo "--- Mascots Development Environment ---"
            echo "Build with: nix build"
            echo "Run with: nix run"
            echo "Or: cargo build --release && ./target/release/mascots"
          '';
        });
      });
}
