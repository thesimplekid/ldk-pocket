{
  description = "LDK Pocket";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/58ac2f0e900fb9d4929b18f4e4c5864aeabeb978";
  inputs.rust-overlay.url = "github:oxalica/rust-overlay";
  inputs.rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  outputs = { nixpkgs, rust-overlay, ... }: let
    system = "x86_64-linux";
    pkgs = import nixpkgs {
      inherit system;
      overlays = [ rust-overlay.overlays.default ];
      config = { allowUnfree = true; android_sdk.accept_license = true; };
    };
    rust = pkgs.rust-bin.stable."1.98.0".default.override {
      extensions = [ "clippy" "rustfmt" ];
      targets = [ "aarch64-linux-android" "x86_64-linux-android" ];
    };
    rustPlatform = pkgs.makeRustPlatform {
      cargo = rust;
      rustc = rust;
    };
    sdk = (pkgs.androidenv.composeAndroidPackages {
      platformVersions = [ "37" ];
      buildToolsVersions = [ "36.0.0" ];
      includeNDK = true;
      ndkVersions = [ "28.2.13676358" ];
      includeEmulator = false;
    }).androidsdk;
    emulatorSdk = (pkgs.androidenv.composeAndroidPackages {
      platformVersions = [ "30" ];
      includeEmulator = true;
      includeSystemImages = true;
      systemImageTypes = [ "default" ];
      abiVersions = [ "x86_64" ];
    }).androidsdk;
    gradleZip = pkgs.fetchurl {
      url = "https://services.gradle.org/distributions/gradle-9.3.1-bin.zip";
      hash = "sha256-smbV/2uQ6tptw7IMsJDjcxMC5VOifF0+TfHw12vq/wY=";
    };
    gradle = pkgs.runCommand "gradle-9.3.1" { nativeBuildInputs = [ pkgs.unzip ]; } ''
      unzip -q ${gradleZip}
      mv gradle-9.3.1 "$out"
      patchShebangs "$out/bin"
    '';
    src = pkgs.lib.fileset.toSource {
      root = ./.;
      fileset = pkgs.lib.fileset.unions [ ./Cargo.lock ./Cargo.toml ./crates ];
    };
    pair = rustPlatform.buildRustPackage {
      pname = "ldk-pocket-pair";
      version = "0.1.0";
      inherit src;
      cargoLock = {
        lockFile = ./Cargo.lock;
        outputHashes."ldk-server-client-0.1.0" = "sha256-4Jm27Ftxq9Lz+9XLQ6oYv6nDCXZ5e22sSaCOQ3BfUJM=";
      };
      cargoBuildFlags = [ "--features" "pair" "--bin" "pair" ];
      meta.mainProgram = "pair";
    };
    androidPackages = with pkgs; [ rust jdk21 just sdk unzip python3 ] ++ [ gradle ];
  in {
    packages.${system} = {
      default = pair;
      inherit pair gradle;
      # CI cache publishing and warm-up.
      attic-client = pkgs.attic-client;
    };
    checks.${system} = {
      inherit pair;
      format = pkgs.runCommand "rustfmt" { nativeBuildInputs = [ rust ]; } ''
        cd ${src}
        cargo fmt --all --check
        touch "$out"
      '';
    };
    devShells.${system} = {
      emulator = pkgs.mkShell {
        packages = androidPackages;
        ANDROID_HOME = "${sdk}/libexec/android-sdk";
        EMULATOR_SDK = "${emulatorSdk}/libexec/android-sdk";
        JAVA_HOME = "${pkgs.jdk21}";
      };
      android = pkgs.mkShell {
        packages = androidPackages;
        ANDROID_HOME = "${sdk}/libexec/android-sdk";
        JAVA_HOME = "${pkgs.jdk21}";
      };
      regtest = pkgs.mkShell {
        # Keep RocksDB allocation and malloc_usable_size on the same allocator.
        ELECTRS_CXX = "${pkgs.stdenv.cc.cc.lib}/lib/libstdc++.so.6";
        packages = with pkgs; [ rust just python3 bitcoind blockstream-electrs pkg-config openssl cmake ];
      };
      default = pkgs.mkShell { packages = with pkgs; [ rust just ]; };
    };
  };
}
