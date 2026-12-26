# Sets up a Raspberry Pi with the e-Paper HAT.
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.hardware.epaper;
in
{
  options.hardware.epaper = {
    enable = lib.mkEnableOption "the Waveshare 13.3inch e-Paper HAT (K)";

    package = lib.mkPackageOption pkgs "epaper" { };

    users = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "alice" ];
      description = "Users who may use the panel without `sudo`.";
    };

    enableSpi = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Whether to enable the SPI bus with a device tree overlay. This is for the
        Raspberry Pi 3, 4 and Zero 2 W. Turn it off if `/dev/spidev0.0` already
        exists, or to enable SPI in another way, as needed for the Raspberry Pi 5.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];

    hardware.deviceTree = lib.mkIf cfg.enableSpi {
      enable = true;
      overlays = [
        {
          name = "epaper-spi0";
          dtsFile = ./spi0.dts;
        }
      ];
    };
    boot.kernelModules = [ "spidev" ];

    users.groups = {
      gpio.members = cfg.users;
      spi.members = cfg.users;
    };
    services.udev.extraRules = ''
      SUBSYSTEM=="spidev", GROUP="spi", MODE="0660"
      SUBSYSTEM=="gpio", KERNEL=="gpiochip*", GROUP="gpio", MODE="0660"
    '';
  };
}
