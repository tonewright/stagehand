# Sources and notices

Stagehand and stagehand-index are licensed under the GNU General Public
License, version 3 or any later version (GPL-3.0-or-later). See LICENSE
for the full text. The same terms cover the examples.

Stagehand uses two GPL-3.0-or-later libraries for game installations.

- [Backline 0.2.0](https://github.com/tonewright/backline/tree/810096cbb9878c1979416a9f7e4bfd178ac04c03) owns placement, receipts and restoration.
- [Prelude 0.1.0](https://github.com/tonewright/prelude/tree/418ceeac7d545e23ff9c85df0093d6e5827342af) provides discovery and launch types through Backline.

The matching source archive contains Cargo.lock, the exact dependency
revisions and the build instructions in docs/RELEASE.md. Each binary
archive includes dependency notices in THIRD-PARTY.txt and Rust standard
library notices in COPYRIGHT-library.html. Third-party components retain
their own licenses.

Overtone binaries, game files and Proton distributions are separate from
Stagehand. The release includes none of them.
