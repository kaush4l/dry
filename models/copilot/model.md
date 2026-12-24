models.about-program

## endpoint
- api: command
- program: copilot
- arguments: -s --no-ask-user --no-custom-instructions --disable-builtin-mcps --deny-tool=shell --deny-tool=write --disallow-temp-dir --no-auto-update
- left: models.left-copilot

<!-- Read from the help of 1.0.129; it was never given a prompt from here. COPILOT_ALLOW_ALL in the person's environment would allow it everything: who runs it takes that out. -->
