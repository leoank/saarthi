# EXP-20261225-cyez13: the official images of distributions without Nix, as they were on 2026-12-25, for one processor.
{ pkgs }:
let
  arch = pkgs.stdenv.hostPlatform.go.GOARCH;
  pull =
    name: tag: of:
    pkgs.dockerTools.pullImage {
      imageName = "docker.io/library/${name}";
      finalImageTag = tag;
      inherit arch;
      os = "linux";
      imageDigest = "sha256:${(of.${arch}).digest}";
      hash = (of.${arch}).hash;
    };
in
builtins.mapAttrs (name: of: pull of.name of.tag of) {
  debian-stable = {
    name = "debian";
    tag = "stable";
    amd64 = {
      digest = "b9526874367bf7eca8a4327b45640e06a6e9852171aec99b6d6488a5d9fb1b38";
      hash = "sha256-jIJ+j4YYBv8vjBi2DprfT4mPGJd28y4bqa6RcNHgk/8=";
    };
    arm64 = {
      digest = "3888f6bb0c00e49b9f86c60fe1c1d683a69c754f22d37bccbcc2edcabc906a58";
      hash = "sha256-gLCHzKk2BgZkf7QKfO593+s8xUjUje2YHlNCJuS5+FY=";
    };
  };
  debian-12 = {
    name = "debian";
    tag = "12";
    amd64 = {
      digest = "33fc44453a598baa52b37ff6508fda79efcf6a2accca7c211eb59251ced5c300";
      hash = "sha256-CmNdNXnNAeNXLbrM7grcsd85nqSLA3nBj50RgoboE9s=";
    };
    arm64 = {
      digest = "d56727949fb4f9227aeabd3a517e10b93351c379e59a05211c9a5242ee02a482";
      hash = "sha256-AJMBL1GY1vx2JRzbtcTIsWZciEcxWE4YJdrlYBiAEUw=";
    };
  };
  ubuntu-2004 = {
    name = "ubuntu";
    tag = "20.04";
    amd64 = {
      digest = "c664f8f86ed5a386b0a340d981b8f81714e21a8b9c73f658c4bea56aa179d54a";
      hash = "sha256-kwlxiwfEu5bRjKukn4KCffs5lThwhK3t9NazEEXqg9U=";
    };
    arm64 = {
      digest = "722ea796ac2d57eeb3627c58a582fc1acc58be51faf815e1bce1682ae5c092f7";
      hash = "sha256-S6Kr+IQJbVXkFyL7gMwBoqNRdoS2pDKhvkaFDdBq48Q=";
    };
  };
  alpine = {
    name = "alpine";
    tag = "3";
    amd64 = {
      digest = "4982316723c1242097cdb63f1362899011d8f95168da8a619a774453b7d9e1c1";
      hash = "sha256-vNMPbpykxa5Tqbxq9cVFgPAGAqnObiRTyCrX4Q5/Zmk=";
    };
    arm64 = {
      digest = "b5ac4df5e99669dffdfe70f57cf3002dc86c84de66424814811c8c035428ed4a";
      hash = "sha256-CsnITlGi10j9g5VCdYdCQ2qqIJy5QsLGw1d/YNumetU=";
    };
  };
  fedora = {
    name = "fedora";
    tag = "latest";
    amd64 = {
      digest = "53d138f25f6738257c78553d51369b662efc0e0eb1cd1556a2fe0ad5a115be88";
      hash = "sha256-Zr4FMFf3GZfv9n0L+CoXaujPzyxl6abHvOH8poJOeqs=";
    };
    arm64 = {
      digest = "1f8c03c8f5e54a976e653197ebc6e675b4b990be5bcfb4b05cfc776808b5e7b3";
      hash = "sha256-uMDUMJbBwhMUUayygvSBtumZvntXSclhhbvzjqCiCxI=";
    };
  };
}
