# The iPhone build

This folder turns the app's program into an iPhone app bundle, `dry.app`,
for the iPhone simulator on this Mac. `Info.plist` says what the bundle is;
`build-sim.sh` builds the program and puts the bundle together under
`target/ios-sim/`. GPUI starts the app the same way as on the desktop: no
Xcode project is needed. The pages, themes and font are inside the program,
and the app keeps its state in its own `Documents/state` folder.

Build, then install and start it in a booted simulator:

```text
crates/app/ios/build-sim.sh
xcrun simctl install booted target/ios-sim/dry.app && xcrun simctl launch booted local.dry.app
```

What an iPhone is expected to do is tested in a booted simulator, with no app installed (`crates/app/src/targets.rs`):

```text
cargo test-phone
```

A real phone needs more, and none of it is set up: a signing identity from
an Apple developer account, a provisioning profile naming the phone, a build
for `aarch64-apple-ios` instead of the simulator's target, and the bundle
signed with that identity instead of the simulator's ad-hoc signature.

The on-screen keyboard that does not come up in the simulator is the simulator, not the app: on a fresh launch (2026-12-16) a tapped box took typed text, so the app asks for the keyboard, while the simulator, told to show its keyboard, said it stays hidden.
It treats the Mac's keyboard as one plugged into the phone, and then hides its own; to see it, turn off I/O > Keyboard > Connect Hardware Keyboard in the Simulator app.
