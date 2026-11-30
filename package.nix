{
  pkgs,
  naersk,
  withDefaultFeatures ? true,
  extraFeatures ? [ ],
}:

naersk.buildPackage {
  src = ./.;
  cargoBuildOptions =
    opts:
    opts
    ++ pkgs.lib.optionals (!withDefaultFeatures) [
      "--no-default-features"
    ]
    ++ pkgs.lib.optionals (extraFeatures != [ ]) [
      "--features"
      (pkgs.lib.concatStringsSep "," extraFeatures)
    ];

  SKIP_FFI_BUILD = true;

  buildInputs = with pkgs; [
    chafa
    glib
  ];
  nativeBuildInputs = with pkgs; [
    makeBinaryWrapper
    pkg-config
  ];

  postInstall = ''
    wrapProgram $out/bin/spyglass \
      --prefix PATH : ${
        pkgs.lib.makeBinPath [
          pkgs.cliphist
          pkgs.wl-clipboard
        ]
      }
  '';
}
