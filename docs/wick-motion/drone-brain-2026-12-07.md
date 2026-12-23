# Drone v2 brain: lighter options than VENTUNO Q (checked 2026-12-07)

**Decision 2026-12-07 (owner): borrow Wick's brain over Wi-Fi.** The drone carries a flight controller, camera and Wi-Fi only; the table below stays as the record of why.

Question: the v2 drone is only the body on built-in Wi-Fi, no antenna module. VENTUNO Q may be too heavy. What lighter brain runs Wick's 4B model?

Carry cost in flight: 126–152 W per kg of payload (derived from DJI specs: Mini 4 Pro 18.96 Wh / 30 min / <249 g ≈ 152 W/kg; Air 3S 62.5 Wh / 41 min / 724 g ≈ 126 W/kg).

| Brain | Weight | 4B decode tok/s | Own draw | Wi-Fi | Price / stock | Flight cost (derived) |
|---|---|---|---|---|---|---|
| VENTUNO Q (today) | 490 g store listing (likely boxed; board + fan not weighed) | 15 measured by us; Qualcomm Genie 15.5 at 1k ctx, 18.0 headline | 7.5 W idle avg, 13.5 W AI avg, 36.6 W peak (datasheet, 12 V) | Wi-Fi 6, on-board antenna | $399, Arduino US, in stock | ~69–88 W at 490 g |
| Jetson Orin NX 16 GB on ARK Jetson PAB carrier | 174 g with heatsink, flight controller, SSD, M.2 Wi-Fi card (ARK) | Qwen3-4B INT4 28.5–31.2; Qwen3.5-4B 26.0–26.6 (NVIDIA TensorRT Edge-LLM v0.11.1) | 10–25 W modes (+40 W, MAXN SUPER) | M.2 card on the carrier, antenna leads | module $1,099 Seeed in stock; carrier $800 ARK in stock; needs a PAB flight controller (ARKV6X bundle listed $750) | ~32–51 W |
| Snapdragon 8 Elite phone (Galaxy S25, reference) | 162 g whole phone incl. battery + screen | 20.2 at 1k ctx, 26.1 headline (Qualcomm Genie); 8 Elite Gen 5: 22.6 / 28.6 | not published | Wi-Fi 7 inside | not checked | ~20–25 W + its own draw |
| Orange Pi 5 Ultra (RK3588) | 60.5 g | Qwen3.5-4B w8a8 6.2 (Rockchip) | Ultra not published (5 Max 10.9 W stress) | Wi-Fi 6E module (AP6611) | 16 GB €628.95 OpenELab EU, in stock | ~8–9 W + own draw |
| Pi 5 + AI HAT+ 2 (Hailo-10H 8 GB) | HAT 19 g + Pi 5 (bare weight not found) | Qwen3-4B 2.07 (Hailo) | 7.2–7.6 W on a 1.5B model (CNX) | 802.11ac built in | Pi 5 16 GB $385 + HAT $200, PiShop in stock | too slow |
| ModalAI VOXL 2 Mini (QRB5165) | 11 g | not published | 0.5–8 W | none built in (USB3 add-on) | $1,349.99, ships in ~60 business days | flight computer, not an LLM brain |
| Radxa Dragon Q6A / RUBIK Pi 3 (QCS6490) | not published | no NPU 4B number; CPU 3B 4.81 | 2.9 / 9.3 W (Q6A) | Q6A needs external antennas; RUBIK Wi-Fi 5 PCB antenna | Q6A 12 GB $249.95 AmeriDroid in stock; RUBIK restocking | too slow / unknown |
| Particle Tachyon (QCM6490) | 55 g approx. | not published | not published | Wi-Fi 6E + 5G, built-in antennas | $529, backorder | unknown |

Key fact: with today's parts, "under 250 g" and "4B at VENTUNO speed on board" can't coexist. The lightest brains at or above VENTUNO speed weigh 162–174 g, and a Mini-class battery alone is 77.9 g, which already reaches 240–252 g before any frame, motors or props.

Coming (not orderable now): Jetson Orin Nano 2 (announced 2026-08-25, first half 2027, NVIDIA claims 2× Orin Nano Super, same form factor); Jetson T3000/T2000 (Q1 2027); Forlinx OK8275AA-C QCS8275 SBC (no price or availability).

Rules: FAA register at 250 g or more, and registered drones broadcast Remote ID; EU C0 = under 250 g including payload.

## Sources

- Qualcomm Qwen3-4B speeds: https://huggingface.co/qualcomm/Qwen3-4B
- NVIDIA TensorRT Edge-LLM data: https://nvidia.github.io/TensorRT-Edge-LLM/latest/user_guide/performance/performance-benchmarks.html
- ARK Jetson PAB carrier (weights, $800, in stock): https://arkelectron.com/product/ark-jetson-pab-carrier/
- Seeed Orin NX 16 GB: https://www.seeedstudio.com/NVIDIA-Jetson-Orin-NX-Module-16GB-p-5524.html
- VENTUNO Q store: https://store-usa.arduino.cc/products/ventuno-q
- VENTUNO Q datasheet: https://docs.arduino.cc/resources/datasheets/ABX00181-datasheet.pdf
- Galaxy S25 weight: https://www.samsung.com/sg/business/smartphones/galaxy-s/galaxy-s25-blueblack-512gb-sm-s931bzkqxsp
- Rockchip RKLLM benchmark: https://github.com/airockchip/rknn-llm/blob/main/benchmark.md
- Orange Pi 5 Ultra: http://www.orangepi.org/html/hardWare/computerAndMicrocontrollers/details/Orange-Pi-5-Ultra.html
- Hailo Qwen3-4B: https://hailo.ai/products/hailo-software/model-explorer/generative-ai/qwen3-4b-instruct-2507/
- VOXL 2 Mini: https://www.modalai.com/products/voxl-2-mini
- Radxa Dragon Q6A review: https://github.com/geerlingguy/sbc-reviews/issues/85
- Particle Tachyon datasheet: https://docs.particle.io/reference/datasheets/tachyon/tachyon-datasheet/
- Jetson Orin Nano 2: https://nvidianews.nvidia.com/news/nvidia-announces-jetson-orin-nano-2-robotics-computer-to-redefine-entry-level-edge-ai
- DJI Mini 4 Pro specs: https://www.dji.com/mini-4-pro/specs
- DJI Air 3S specs: https://www.dji.com/air-3s/specs
- FAA registration: https://www.faa.gov/uas/recreational_flyers
- FAA Remote ID: https://www.faa.gov/uas/getting_started/remote_id
- EASA C0: https://www.easa.europa.eu/en/easy-access-rules/d0593e/ERULES-1963177438-15499
