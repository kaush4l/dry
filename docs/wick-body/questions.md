# Wick body: parts map and the questions before design

Started 2026-12-07. One list; update a row when its answer lands.

**Method (owner, 2026-12-07):** no kit-first trial and error. Map the parts, learn each part, check how they fit together, design, and only then buy.

**Who answers each question:**
- **You**: a decision only the owner can make.
- **Research**: answered from makers' documents and published measurements, before buying.
- **Test**: needs the part in hand, and is done before the next purchase.

## Why: what the kit-first build taught (26 Nov – 7 Dec)

- The board would not boot from the bank through the USB-C-to-barrel adapter (11-30). It is still not known whether the bank or the second cable caused it.
- The board's one USB-C port is both power and data. The screen, the hub and the Wi-Fi stick competed for it (12-01).
- Both USB-A ports share one PCIe Gen2 x1 lane with the Wi-Fi and the NVMe, about 4 Gb/s in total (11-29).
- The kit came with no plate and no manual. Its frame is an H, not side rails (12-03).
- Each motor stalls at 2.4–3.1 A. Four can pull about 10–12 A, against a 3 A USB-C port (12-07 report).
- The motor encoders are rated 3.5–5 V, but the Yahboom encoder header gives 3.3 V. Untested (12-01).
- The motor power plan moved from a 20 V trigger to 9 V, then to 12 V (12-04 to 12-07).
- The room camera was blocked by import clearance (11-27).
- The owner has no wiring tools, so the plan had to become plug-in only (12-04).

## Layer 1: Purpose (You). Answer first; every later layer depends on it.

| # | Question | Known so far | Status |
|---|---|---|---|
| P1 | What is this version for, in one sentence? | "My own personal server assistant that can watch and talk as primary. To guide me step by step in a project." (12-07) | Answered 12-07 |
| P2 | Which jobs does it do now, and which come later? | Owner: "Nothing" (12-07). Read as: no jobs beyond P1; moving and flying come from the bodies, not from the core | Answered 12-07; reading to confirm |
| P3 | Where does it live and travel? | "Basically my room." Build the body ourselves, 3D printed. One controller board, parts that turn power into motion, a detachable middle body that drives or flies, battery, motors and connections mostly the same in both, and one camera that works in both (12-07) | Answered 12-07 |
| P4 | How long must it run? | Capacity first: run time is estimated from the energy the pack gives, not worked back from a target. More run time = a second identical pack (12-07) | Answered 12-07 |
| P5 | Which modes are there, and which parts ride in each? | Screen = add-on for show, may be absent on later builds. "The body is the control unit", and bodies provide the different capabilities (drive, fly) (12-07) | Answered 12-07 |
| P6 | What would make it a failure even if it works? | Sound ("the point is to make a no sound"), and not being modular (12-07) | Answered 12-07 |
| P7 | What are the budget and the date for this version? | No fixed budget; judged by the value a part brings (12-07) | Answered 12-07 |

## Layer 2: Whole-machine choices (Research lays out the options; You pick)

| # | Question | Known so far | Status |
|---|---|---|---|
| S0 | Does the brain ride in the core? | Owner (12-07): yes, expected to ride; weight options under consideration | Decided 12-07; which brain flies is open |
| S1 | Power: one battery or separate brain and motor supplies? One bus voltage? How many conversions? Charge while running? A dock? | Owner (12-07): two identical packs; for the best build, two Anker Prime 27K 250W (A1340). Set by need and by the weight we can handle; estimate once the parts are enclosed. Research (12-07): the packs can't feed flight (below), so in fly mode they stay on the drive body | Owner decided: two packs |
| S2 | Data: which connection does each part use? | Owner (12-07): the board may not be VENTUNO; if the design is good, pick another, or estimate the power to lift VENTUNO with the body. Board facts: 1 USB-C (power and data), 2 USB-A on the shared Gen2 x1, empty M.2 2230 (PCIe Gen4 x4), 3 MIPI CSI (22-pin), Qwiic, 40-pin header, 2.5 GbE, HDMI | Waits on where the brain lives |
| S3 | Motion control: what keeps wheel speed steady, and what stops the wheels if Linux hangs? | Owner (12-07): depends on the board; VENTUNO is the current heart | Research owes a board-neutral stop |
| S4 | Module standard: how does a module attach (mount, latch, connector), with no tools? | Owner (12-07): "Need solution." Plug-in only (12-04). Options researched 12-07 (section below) | Owner to pick |
| S5 | Heat and noise | Owner (12-07): the most efficient and quietest parts possible; there can be segments and levels | Owner answered |
| S6 | Network | Built-in Wi-Fi only. No A9000; it was a test, maybe for the Raspberry Pi later (12-07) | Decided 12-07 |
| S7 | Safety: current limits, an off switch, falls, without wiring tools | Owner (12-07): "What is the best option." | Research owes a pick |
| S8 | Structure, weight and balance | Owner (12-07): we design and build the structure ourselves | Owner answered |

### Research findings that the 12-07 answers raised

- **The drive-or-fly idea exists and works.** Duawlfin (UC Berkeley HiPeR Lab, 2025; IEEE RA-L): about 800 g, four A2212 1400 kV brushless outrunners on 8-inch props, a 3S 2200 mAh LiPo, a PixRacer R15 flight controller. Motors 1 and 2 drive the right wheel and 3 and 4 the left, through belts into a differential on each side; one-way bearings let the props freewheel when the motors reverse. Switching modes = reversing spin, no reconfiguration. It turns in place. Flying vs driving at 1.0 m/s: 124.6 W vs 3.9 W (Table II). Climbs 30° slopes. CAD and BOM open-sourced; license not stated; noise not measured; props still turn slowly on the ground. https://arxiv.org/abs/2505.13836, https://sites.google.com/view/duawlfin
- **Wick's owned motors are brushed gearmotors**, not brushless (JGB37-520 class, 1:30, carbon brushes; motion report P24–P26). They can't fly, so sharing motors between drive and fly needs brushless drone motors.
- **A USB-C bank can't feed flight.** The RAPID Pro X gives 140 W at most from one port and 300 W in total, and weighs 0.70 kg for 99.5 Wh. Duawlfin needed 124.6 W in the air at 0.8 kg, from a 24.4 Wh drone pack. A flying core carrying VENTUNO and the bank would weigh roughly 1.7 kg or more with its fly body and need about 200–260 W to hover (derived from the motion report's prop table and the measured hybrids). A shared battery for both modes has to be a drone pack (LiPo or high-drain Li-ion with an XT60-type plug).
- **Flight can't be quiet.** A 249 g DJI Mini 4 Pro is certified at 74 dB(A) sound power as C0 and 81 dB(A) as C1 (EASA register, DJI declaration); one forum test read 67 dB at 1 m. Brushless hub wheels run at 50 dB or less (motion report G18). So "no sound" can hold in drive mode only; flight is a loud level by physics.
- **Anker Prime 27K 250W (A1340), read 12-07 on anker.com:** 27,650 mAh (7 × 3,950 mAh), about 99.5 Wh (derived at 3.6 V; the page gives no Wh), 665 g, 57 × 49.7 × 161.7 mm. Two USB-C ports, each 5/9/12/15/20/28 V and 3.3–21 V at up to 5 A (12 V at 3 A is listed, so the 12 V motor lead works); one USB-A; 250 W total, sharing not stated. Input 140 W per USB-C, 170 W on both, and a 100 W pogo-pin input (a dock contact). Screen and Bluetooth app. Not stated: chemistry, cycle rating, pass-through, airline statement. $179.99, in stock.
- **Against the owned RAPID Pro X:** same ~99.5 Wh; Anker 35 g lighter, two 140 W ports instead of one (plus two 65 W), 250 W total instead of 300 W; the RAPID publishes 300 cycles to 80%, Anker publishes none. Two identical packs = one more RAPID ($179.99) or two Anker ($359.98, with the RAPID returned by 2027-01-31).
- **Two packs, capacity first (derived, 85% conversion):** ~199 Wh, ~169 Wh usable. The brain alone at its datasheet 7.5–13.5 W average runs about 12–22 h on both; driving adds 0–30 W while moving. Without wiring, the simplest split is one pack on the brain and one on the motors.
- **Weight matters only in the air.** On wheels, 2 kg costs about 3 Wh a day (motion report). In the air, each 100 g costs about 13–16 W to hover (derived from 126–156 W/kg: DJI specs and Duawlfin), before the frame grows to carry it.
- **The packs can't fly**, whatever the brain: 140 W per port at most, and USB PD allows overload for only 1–10 ms (motion report P28). So the fly body brings its own drone pack. Shared across modes: core, motors pattern and connections; not the battery.
- **Which brain flies in the core (derived carry cost = weight × 13–16 W per 100 g):**

| Brain | Weight | Carry cost in the air | Own draw | Qwen3-4B speed | Price, stock |
|---|---|---|---|---|---|
| VENTUNO Q (owned) | not published by Arduino (checked 12-07); listings: 490 g Arduino store, 0.502 kg Waveshare (label unread, page behind a bot check); 160 × 100 mm board, 25.8 mm tall without the cooler. Owner has no scale: design to 0.5 kg as the upper bound | 65–80 W at the 0.5 kg bound | 7.5 W idle, 13.5 W AI average | 15 tok/s (ours) | owned |
| Jetson Orin NX 16 GB on ARK PAB carrier | 174 g with its flight controller, Wi-Fi card and SSD | 23–28 W | 10–25 W modes | 28.5–31.2 tok/s (NVIDIA) | ~$2,650 with the ARKV6X flight controller (listings), in stock |
| Snapdragon 8 Elite phone | 162 g with battery, cameras, mic, speaker, screen | 21–26 W | not published | 20–23 tok/s at 1k context (Qualcomm) | own-OS plan waits on kernel trees |

Sources for the brains: docs/wick-motion/drone-brain-2026-12-07.md.

### S4: the core–body joint (researched 12-07)

**What the joint must do:** attach and release by hand; locate the same way every time (the camera stays aimed); hold in flight; carry the brain's power one way and a control link both ways; plug-in parts only.

**Loads.** A 405 g quad with thrust 4.15× its weight peaked above 3 g (https://arxiv.org/pdf/2511.05426), so a 0.6 kg core pulls about 20–40 N on its lock in flight (derived). ArduPilot: vibration under 30 m/s² is normally fine; over 60 m/s² nearly always causes trouble (https://ardupilot.org/copter/docs/common-measuring-vibration.html). Drops of a rigid 890 g quad from 0.3, 0.5 and 0.7 m peaked at 1,809, 2,774 and 3,649 m/s², about 184–372 g (https://arxiv.org/html/2305.14680, Table II): 1–2 kN on a 0.6 kg core (derived). No hand latch holds that, so the design rule is: thrust and landings push the core *into* its seat, the lock only resists pull-off, and bumpers on the shell take crashes.

**Mechanical precedent: toolchangers.** 3D-printer toolchangers swap heads by hand or by machine thousands of times and land in the same place:
- E3D ToolChanger: three balls in V-grooves (made of dowel pins) plus a sprung bayonet cam-lock; "precision better than 5um". E3D tried toggle locks and permanent magnets and dropped them because they "conflicted with precision locationing" (https://e3d-online.com/blogs/news/research-and-development-motion-system-and-tool-changer).
- Jubilee (CC BY 4.0, certified open-source hardware): same plate pattern, 6 mm balls, a Delrin helix wedge, a spring setting the clamp force; plates "tested beyond 10,000 tool changes without any apparent wear" (https://jubilee3d.github.io/faqs/e3d_toolplates.html, https://github.com/machineagency/jubilee).
- Printed versions work: round-head screws as balls in PLA (Pipettin-bot, CERN-OHL-S-2.0); stainless balls and dowel pins in printed parts, largest practical sizes, thick walls (https://henryquach.org/kinematic.html). Grooves at 45° to the ball triangle for even stiffness; magnets suit light loads only (Slocum review, https://web.mit.edu/course/2/2.70/Reading%20Materials/Kinematic%20coupling%20review%20article.pdf).
- Rejected: slide rails (power-tool style) wobble unless wedged, and printed rails wear; magnets alone add nothing in a crash and sit near the flight controller's compass.

**Electrical: what crosses.** The board has two USB-A host ports as well as its USB-C (https://docs.arduino.cc/hardware/ventuno-q), so data need not share the USB-C port: the 12-01 fight over that port goes away.
- Power: every body hands the core USB-C PD. Drive body: one bank feeds only the brain (nothing else plugged into that bank; one user saw an Anker bank cut power 1–2 s when another port changed, user report). Fly body: drone pack → iFlight PD100W adapter (2–6S, 7.4–30 V in; USB-C out up to 20 V 5 A, 100 W; 48 g; $25.99 in stock; input plug not named on the page, check before buying) → USB-C into the core (https://shop.iflight.com/product-cat123/PD100W-Adapter-Pro2293).
- Data: a USB cable from the core's USB-A to the body's controller (motor board, or flight controller over MAVLink). PX4 blocks arming with USB connected unless its USB check (CBRK_USB_CHK) is changed; check for the firmware we pick.
- Port on the shell: panel-mount USB-C extensions, e.g. Coolgear CG-U3CMCF-PM (10 Gbps, 3 A, two screws, ~$16), SparkFun CAB-15455 ($14.95, two M3 screws), Adafruit 4218 ($9.95, nut mount). The Type-C spec defines no C-to-C extension, so these sit outside it.
- Avoid: a USB-C hub at the joint (Anker: unplugging the hub's PD input drops connected devices unless the host supports Fast Role Swap; the hub keeps ~15 W; https://service.anker.com/article-description/Why-does-the-hub-disconnect-and-reconnect-when-I-unplug-the-PD-wall-charger-A210C); magnetic USB-C adapters (no certification, arcing and debris risks, https://www.pcworld.com/article/2307079/dont-buy-these-dangerous-usb-c-accessories.html); pre-wired magnetic pogo pairs (none found that plug in on both ends at 3 A or more).
- Type-C spec: connectors rated at least 10,000 mating cycles; docks must provide their own alignment, and the spec gives no tolerance numbers (Release 1.2, §3.8.1.3, §3.9).

**Options:**
1. **Seat + spring twist-lock + two hand-plugged cables** (USB-C power, USB data). All standard certified cables; a swap = turn the lock, plug two cables. Risk: a forgotten plug; cables need clips so flight can't pull them.
2. **Same seat, plugs that mate as the core seats** (a floating USB-C plug in each body). One motion. Risk: no published alignment numbers, an off-spec extension in the path, and an untested floating plug under flight vibration.
3. **Magnets + snap latch + one plug through a hub or magnetic adapter.** Rejected: power drops reboot the brain, magnets near the compass, adapters outside the spec.

**Pick: 1 now, built so 2 can drop in later.** The seat and lock are the hard part and serve both; self-mating plugs become an upgrade once the seat is proven.

**Found while checking (pack choice):** the Anker A1340 "disables its power output while recharging on the base"; it supports pass-through "excluding recharging on the base" (Anker FAQ, https://www.manualslib.com/manual/3809567/Anker-A1340.html). So a dock that charges the Anker through its base can't keep the brain running; charging over USB-C can. The RAPID Pro X drops C2 and C3 to 10 W each while charging.

**Unverified:** Arduino's user manual (as read by a research agent) gives the barrel as 5.5×2.1 mm, 7–24 V, and says the barrel powers the board when both are connected while USB-C keeps PD and data; retailers list 12–24 V. Not needed for option 1.

## Layer 3: Parts (Research; one row per part)

For each part, learn: its job, the specs that matter, power in, data link, mount, size and weight, heat and noise, how good its documentation is, stock, return window, and upgrade path.

| Part | Job | Have it? | Known | Still to learn |
|---|---|---|---|---|
| Brain: VENTUNO Q | think, host, see | Owned | 16 GB, Wi-Fi 6, 7.5 W idle average (datasheet), 11.6–12.5 W measured with the hotspot, A9000 and drive (12-01), 36.6 W peak; STM32H5 microcontroller; LED matrix | Real weight with the fan; boot on the bank; draw with our services running |
| Storage: 4 TB NVMe in a USB case (RTL9210) | files, models | Owned | Shares the USB Gen2 x1 lane | Move to the M.2 2230 slot? Drive sizes and heat |
| Battery: two identical packs (owner 12-07) | power the drive body and the core on the ground | RAPID Pro X going back (owner 12-07); candidate pair = Anker Prime A1340, not bought | RAPID: 99.5 Wh, 0.70 kg, C1 140 W, C2 and C3 65 W, 12 V on every USB-C, C2+C3 drop to 10 W each while charging. Anker: see findings | Its own draw; the boot problem; which pair; never flies |
| Motor driver: Yahboom 4-channel | drive wheels | Arrives Dec 17 | STM32F103, 5–12 V screw terminal, 4 A per motor, UART over its Type-C or I2C | Encoder voltage fit; can it link to the board without using a USB port? |
| Drivetrain: MC400 mecanum kit | move | Going back (owner 12-07) | 37 mm 12 V brushed gearmotors, 97 mm wheels, H frame | Conflicts with P6 (rollers and spur gears are the noisy part) and can't be shared with flight; keep or return is the owner's call once the core is set |
| Shared drive-and-fly motors | fly, and drive through belts and differentials | None | Duawlfin pattern: brushless outrunners, one-way bearings, a belt and differential per side | Sizes for our core's weight; drive-mode noise (unmeasured in the paper) |
| Body controller | keep wheels and rotors safe on its own | None | A flight controller flies; something must stop the wheels if the brain or link drops | Which board (S3) |
| Shared pack | power both modes | None | Must be a drone pack for flight (current and weight) | Cells, capacity, charger that needs no wiring |
| 3D printer | make the structure | Owner's plan (12-07) | none yet | Bed size for the core and the bodies; materials |
| Frame and deck | hold modules | None | 2020 T-slot plan | Module standard (S4) |
| Room camera | see | None | Arducam IMX577 (B0488) is the MIPI camera Arduino supports; import-blocked | A MIPI camera that can actually be bought |
| Mic and speaker | listen, talk | Parked | One user, a 3–5 W speaker is enough (11-23) | Parts; connection (USB or I2S) |
| Status light | show state at a glance | On the board | 8×13 LED matrix + 4 RGB LEDs, driven by the microcontroller; Modulino Pixels $9.90 | What it should show (P2) |
| Obstacle sensing | avoid bumps and falls | None | Build-sheet options: lidar, ToF, depth camera | Needed for P3? |
| Dock and charger | recharge | None | The bank's magnetic block charges it through pogo pins (12-01) | Contacts, alignment, plug-in only |
| Leads and adapters | join power | Some | Arduino USB-C-to-barrel lead; 12 V trigger lead planned | Fewest conversions (S1) |

Off the body now: the espresso 15.6" screen (bench and recovery; kept), the keyboard hub (bench). Going back to Amazon by 2027-01-31 (owner 12-07): MC400 kit, RAPID Pro X, A9000. Kept: VENTUNO Q, screen, 4 TB NVMe, hub; Yahboom driver (arrives Dec 17) not on the return list.

## Layer 4: Compatibility checks before buying

| Pair | Question | Who |
|---|---|---|
| Board and bank | Does the board boot and stay up on the bank, on which port, with nothing else plugged in? | Test (owed since 11-30) |
| Bank and motors | Four stalls (~10–12 A) against a 3 A port: is a ramp enough? | Test with the meter |
| Driver and encoders | 3.3 V header against a 3.5–5 V Hall rating | Research, then Test |
| Board and driver | Which link: USB (uses a scarce port), or UART/I2C on header pins with plug-in leads? | Research |
| Board and camera | Which sensors the board's camera stack supports on the 22-pin MIPI ports | Research |
| Board and storage | Shared USB lane or the M.2 2230 slot | Research |
| Board USB-C budget | 15 W for everything the board powers | Test with the meter |
| Body and dock | A contact type that needs no wiring | Research |

## Practice before buying (found 12-07)

Browser labs where boards, wires and power can be tried before any part is bought. None holds Wick's exact parts; each fills in with the nearest stand-in.

| Lab | Cost | What it covers for Wick | What it lacks |
|---|---|---|---|
| iynk.tech (Studio, Robotics lab, Drone lab) | Free, no account, saved in the browser | TB6612FNG and L298N drivers, TT gearmotor with encoder, PID speed bench, LM2596 buck and brownout, 2S LiPo, MPU-6050, Raspberry Pi 4/5 on 5.1 V 5 A USB-C (stand-in for the Linux brain), Nucleo-F401RE (stand-in for the STM32 driver), 13 drones with thrust:weight and flight-time maths plus a flight sim | VENTUNO Q, the Yahboom 4-ch driver, JGB37-520 motors, USB-C PD packs, cameras; code runs in its own interpreter, not on a compiled chip; source not yet public |
| robotics-lab.si | 3 missions free, $10 once for all | 8 boards incl. Raspberry Pi 4 and STM32 Blue Pill; guided wiring missions, rebuild-from-memory drill | No power or drone maths; a wiring trainer, not a free-form bench |
| Faber (github.com/lausuarez02/faber) | Free, Apache-2.0, runs on this Mac | Real compiled firmware on emulated chips (STM32 Blue Pill/Black Pill via Renode), L298N, DC motor, LiPo, 2D rover physics, parts made from a description (a UART device fits the Yahboom driver), printable case export, MCP tools an agent can drive | New (created 2026-11-09), one author; needs Node 24, pnpm and toolchain downloads; no Linux board |

The bench itself: ~/Downloads/Dev/wick-bench (design in docs/design.md, approved 2026-12-08).

## Order

1. Purpose, P1–P7 (You).
2. Options for S1–S8 (Research), then your picks.
3. Parts research, row by row.
4. Compatibility checks.
5. Tests with the parts already owned.
6. Design document.
7. Your approval.
8. Buy.
