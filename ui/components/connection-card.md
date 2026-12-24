This app's connection to a server: how it stands, what the server refused
last, and the button that ends it.

## layout
- card: {connection-card.title}
  - label: {state}
    - about: {about}
  - row
    - button.quiet.small: {disconnect}
      - call: disconnect
