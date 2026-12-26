{
  lib,
  stdenv,
  buildPythonPackage,
  epaper,
  pillow,
  python,
}:

buildPythonPackage {
  pname = "epaper";
  inherit (epaper) version;
  pyproject = false;

  src = ../epaper/python;

  postPatch = ''
    substituteInPlace epaper.py --replace-fail \
      'Path(__file__).resolve().parents[2] / "target" / "release" / name' \
      '"${lib.getLib epaper}/lib/libepaper${stdenv.hostPlatform.extensions.sharedLibrary}"'
  '';

  installPhase = ''
    runHook preInstall
    install -Dm644 epaper.py -t $out/${python.sitePackages}
    runHook postInstall
  '';

  # Pillow is optional. The tests don't use the panel.
  nativeCheckInputs = [ pillow ];
  checkPhase = ''
    runHook preCheck
    ${python.interpreter} test_epaper.py
    runHook postCheck
  '';
  pythonImportsCheck = [ "epaper" ];

  meta = {
    inherit (epaper.meta) homepage license;
    description = "Python module for the Waveshare 13.3inch e-Paper HAT (K)";
  };
}
