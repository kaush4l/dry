Pairing this app with another: both ends of it. This app as a server: its
switches, what paired devices may do, and the phone that is its remote
control, made by scanning a QR picture, which sees only or types as the
person. And the server this app is paired with: the boxes to pair with
one, then its sessions, which run there. "Sessions on the server" asks it
for them; "Attach" shows one of them here, to be typed into from here;
"+ shell there" opens a new shell on it and attaches to that.

## content
- breadcrumb
- page-title
- server-card: server
- remote-card: remote
- remote-code-card: remote-code
- remote-phone-card: remote-phone
- connection-card: connection
- looked-card: looked
- connect-card: connect

## right
- far-server-card: far-server
  - empty: Sessions on the server
    - about: Pair with a server first, then ask it for its sessions. They run there, and show here once attached.
- far-session: far-sessions
  - empty: None listed
    - about: The server's sessions are listed here once it was asked.
- row
  - button.quiet.small: Sessions on the server
    - call: far-sessions
  - button.quiet.small: + shell there
    - call: start-session
      - kind: shell
      - mode: connect
