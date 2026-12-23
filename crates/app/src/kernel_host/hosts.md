# The hosts a Linux machine may fetch from

A Linux machine of the app's reaches no network until you switch its
network on (`allow_machine_network`). Then it may open connections to the
hosts below, by these exact names, on ports 80 and 443, and to nothing
else: not this Mac, not your home network, no address given as numbers.

To change the list, keep your own copy of this file in the app's state as
`machines/hosts.md`: it then takes this one's place, whole. A line that is
not `- a.host.name` is words for the reader. A machine reads the list when
it starts.

## Alpine (apk)
- dl-cdn.alpinelinux.org: Alpine's packages, the mirror its image names

## npm
- registry.npmjs.org: npm's packages

## Python (pip)
- pypi.org: the index pip asks
- files.pythonhosted.org: the files it then fetches

## Java (Maven, Gradle)
- repo.maven.apache.org: Maven Central, as Maven names it
- repo1.maven.org: Maven Central, as others name it

## Debian (apt), for a machine booted from a Debian image
- deb.debian.org: Debian's packages
- security.debian.org: Debian's security updates
