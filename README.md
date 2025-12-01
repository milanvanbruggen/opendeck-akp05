# OpenDeck AKP05 Plugin

An unofficial OpenDeck plugin for **Ajazz AKP05** / **Stream Dock MBox 293N4** device.

This plugin is a fork of [opendeck-akp153](https://github.com/4ndv/opendeck-akp153) by Andrey Viktorov, modified to support the AKP05 device which uses a different (proprietary) protocol.

## Device Support

- **Ajazz AKP05** (VID: 0x0300, PID: 0x3004)
- Also known as: Stream Dock MBox 293N4

### Layout
- 10 LCD buttons (2 rows × 5 columns)
- 4 rotary encoders
- 1 touch strip

## Installation

1. Download the latest `.opendeck` file from the [Releases](releases) page
2. Double-click to install in OpenDeck
3. On Linux, you may need to copy the udev rules:
   ```bash
   sudo cp 40-opendeck-akp05.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules
   ```

## Building

See [BUILD.md](BUILD.md) for build instructions.

## Differences from Standard Devices

The AKP05 uses a proprietary HID protocol that differs from standard Mirabox/Ajazz devices:
- Custom initialization sequence required
- Proprietary packet format for display updates
- Custom input event mapping

The plugin includes a custom driver (`src/akp05.rs`) to handle this protocol.

## Acknowledgments

- Original plugin by [Andrey Viktorov (@4ndv)](https://github.com/4ndv)
- Based on the [mirajazz](https://github.com/4ndv/mirajazz) library
- Protocol reverse-engineered from [mirabox-streamdock-node](https://github.com/rigor789/mirabox-streamdock-node)

## License

GPLv3 - See [LICENSE](LICENSE) file for details.
