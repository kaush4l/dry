The keys in force: every chord that does something, what it does, and
which file says so. Nothing is changed here yet: the keys are files.

## content
- breadcrumb
- page-title
- label: To change one, write it in the file `keys.md` of the app's state folder (`state/keys.md`), as `ui/keys.md` writes its own, where `- cmd-j: open-next-waiting` binds a chord and `- cmd-j: nothing` takes one away; it is read at the start and at every refresh.
- card
  - key-line: keys
    - empty: No key is bound
      - about: Every chord is bound to `nothing`, or the keys file is empty.

## right
- app-card: app
- card: Palette
  - label: Everything the app does with one press, to search
  - palette: Search and run
