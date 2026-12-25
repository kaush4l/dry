models.about-program

## endpoint
- api: command
- program: copilot
- arguments: -s --no-ask-user --no-custom-instructions --disable-builtin-mcps --deny-tool=shell --deny-tool=write --disallow-temp-dir --no-auto-update
- picture: --attachment {file}
- without: COPILOT_ALLOW_ALL
- left: models.left-copilot

<!-- Read from the help of 1.0.129; it was never given a prompt from here. COPILOT_ALLOW_ALL in the person's environment would allow it everything, so it does not get that. Asked once on 2026-12-24 with a picture, it said "No supported model available" for the account that was signed in, so how it is shown one is from its help alone. -->
