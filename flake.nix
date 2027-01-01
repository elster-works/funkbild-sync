{
  description = "Funkbild Sync desktop app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      inherit (nixpkgs) lib;
      eachSystem =
        f:
        lib.genAttrs [ "x86_64-linux" "aarch64-darwin" ] (system: f nixpkgs.legacyPackages.${system});

      # Rune loads these at runtime on Linux.
      gstPlugins = pkgs: with pkgs.gst_all_1; [
        gstreamer
        gst-plugins-base
        gst-plugins-good
        gst-plugins-bad
        gst-libav
      ];
      gstPath = pkgs: lib.makeSearchPath "lib/gstreamer-1.0" (gstPlugins pkgs);
      libraries =
        pkgs:
        lib.optionals pkgs.stdenv.hostPlatform.isLinux (
          with pkgs;
          [
            dbus
            fontconfig
            glib
            gst_all_1.gstreamer
            gst_all_1.gst-plugins-base
            libGL
            libx11
            libxcb
            libxkbcommon
            openssl
            vulkan-loader
            wayland
          ]
        )
        # AppKit selects the window controls by linked SDK. Keep the existing
        # deployment target so older Macs still get their own native controls.
        ++ lib.optional pkgs.stdenv.hostPlatform.isDarwin pkgs.apple-sdk_27;
    in
    {
      packages = eachSystem (pkgs: rec {
        funkbild-sync = pkgs.callPackage ./packaging/nix/package.nix {
          libraries = libraries pkgs;
          gstPluginPath = gstPath pkgs;
        };
        default = funkbild-sync;
      });

      devShells = eachSystem (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            ffmpeg-headless
            clippy
            pkg-config
            rustc
            rustfmt
          ];

          buildInputs = libraries pkgs;
          env = lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            LD_LIBRARY_PATH = lib.makeLibraryPath (libraries pkgs);
            GST_PLUGIN_SYSTEM_PATH_1_0 = gstPath pkgs;
            # Opt into software rendering with VK_DRIVER_FILES=$LAVAPIPE_ICD.
            LAVAPIPE_ICD = "${pkgs.mesa}/share/vulkan/icd.d/lvp_icd.x86_64.json";
          };
        };
      });
    };
}
