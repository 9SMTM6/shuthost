# Changelog

Notable changes to ShutHost are documented here, newest first, starting at **1.2.0**.
Releases that shipped without notes are omitted, and binaries, installer scripts, SHA-256
digests and container images for every version stay on the
[releases page](https://github.com/9SMTM6/shuthost/releases), which each entry links to.

Entries up to **1.9.6** were generated from those GitHub release notes via an LLM; everything
after that is recorded by hand, as described in the [contributing guidelines](docs/CONTRIBUTING.md#changelog).

## [Unreleased]

- **Potentially breaking:** 
  - unknown keys and tables in the config file are now rejected instead of silently ignored. 
  - `[server.auth]` must configure exactly one auth mode, which was previously documented but not enforced, and as a result, when more than one entry was defined, the winning configuration was not well defined.
  - Also `cookie_secret` is now forbidden at top level `[server.auth]`, which was previously allowed - and read - but undocumented.
- config hot reloading no longer dies after a failed reload: the watcher previously stopped watching the file entirely on the first parse/validation error; it now logs the error (deduplicating repeated identical failures) and keeps watching, applying the next successful reload.
- Fix [only influences demo]: the take/release buttons on the host detail page now work in the live demo instead of 404ing.
- the frontend now runs on Solid 2 and peers. During the migration we found an fixed an issue: 
  - The host detail page's "Agent version" / "Init system" / "Last online" / hooks fields no longer freeze at first render, so they now follow live coordinator updates.
- coordinator binaries are no longer published for Intel macOS: GitHub's macOS runner pool is currently short on capacity, and this drops long running macOS jobs, so Darwin *coordinators* are now Apple Silicon only. The Intel macOS host agent is unaffected — it is still built and embedded into the coordinator, so Intel Macs still work fine as controlled hosts. If you actually run the coordinator on an Intel Mac, please open an issue and say so; the assumption behind this change is that nobody does.
- `CHANGELOG.md` is now the source of truth for what changed in a release, with history backfilled to **1.2.0**. GitHub release notes carry the artifacts plus the generated PR list, which is a checklist for missed entries rather than the change list, and the `## Changes not tracked in a PR:` commit-message block the release job used to read is gone.
- persisted timestamps in the coordinator database are normalized to SQLite's native UTC form (`YYYY-MM-DD HH:MM:SS`), which drops subsecond precision; a migration rewrites existing rows on upgrade, while the API keeps serving RFC 3339. Done by moving from `chrono` to the `time` crate.
- architecture diagrams etc. are now rendered with the actual fonts, so the workaround that stripped embedded fonts to keep them small is gone - the files ended up about the same size anyway.
- dependency updates across the workspace and the frontend, including breaking upgrades to `notify` (config file watching), `axum-server` and `nix`.
- CI spends fewer minutes: jobs moved off the concurrency-limited macOS runners onto `ubuntu-slim` containers, and outdated runs are cancelled.

## [1.9.6] - 2026-10-25

- this fixes a potential security issue pointed out by abdurazzoqovjavohir700@gmail.com, where comparisons with secrets were not constant-time, making this a potential sidechannel attack.
- updating dependencies, which hopefully removes potentially embedded root certificates from emudra
- Offer frontend endpoints with HMAC auth by @9SMTM6 in [#66](https://github.com/9SMTM6/shuthost/pull/66)

[1.9.5...1.9.6](https://github.com/9SMTM6/shuthost/compare/1.9.5...1.9.6) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.6)

## [1.9.5] - 2026-07-21

- in addition to the mentioned icon, this release also serves the purpose of bringing online the cost calculator that is referenced in the readme.
- [Feature] New Icon and cost calculation by @9SMTM6 in [#64](https://github.com/9SMTM6/shuthost/pull/64)

[1.9.4...1.9.5](https://github.com/9SMTM6/shuthost/compare/1.9.4...1.9.5) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.5)

## [1.9.4] - 2026-07-13

- this includes some - hopeful -fixes for the live demo. The main application should not have been hurt by these issues

[1.9.3...1.9.4](https://github.com/9SMTM6/shuthost/compare/1.9.3...1.9.4) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.4)

## [1.9.3] - 2026-07-13

- update relative time descriptions ("5 mins ago") every minute
- a bunch of dependency updates and refactors
- switch actions column back to the end of the table, since we now have a dedicated mobile view
- improved error reporting when failing interactions with the system init system (systemd, openrc, launchd) during installation
- improved font sizing and rendering in diagrams - that same improvement has been in the readme for a while, now these artifacts are part of an actual release :-P.
- WebUI: Display startup hooks by @9SMTM6 in [#61](https://github.com/9SMTM6/shuthost/pull/61)
- Refactor: Frontend cleanup by @9SMTM6 in [#63](https://github.com/9SMTM6/shuthost/pull/63)

[1.9.2...1.9.3](https://github.com/9SMTM6/shuthost/compare/1.9.2...1.9.3) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.3)

## [1.9.2] - 2026-06-08

- expand some in-app documentation
- add a delay option for both http and exec hooks
- add info about enforce_state to the GUI
- Depend on host actor, fix notification issue by @9SMTM6 in [#58](https://github.com/9SMTM6/shuthost/pull/58)
- Support rpm-ostree kind immutable distros by @9SMTM6 in [#59](https://github.com/9SMTM6/shuthost/pull/59)
- Fix ostree support changes by @9SMTM6 in [#60](https://github.com/9SMTM6/shuthost/pull/60)

[1.9.1...1.9.2](https://github.com/9SMTM6/shuthost/compare/1.9.1...1.9.2) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.2)

## [1.9.1] - 2026-05-30

- fix CI to actually release this release

[1.9.0...1.9.1](https://github.com/9SMTM6/shuthost/compare/1.9.0...1.9.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.9.1)

## [1.8.1] - 2026-05-27

- a few fixes for the demo page
- adding webhooks as alternative to PWA notifications (these are also easier to test)
- Add Webhooks for notifications, use them to integration test notifications by @9SMTM6 in [#54](https://github.com/9SMTM6/shuthost/pull/54)

[1.8.0...1.8.1](https://github.com/9SMTM6/shuthost/compare/1.8.0...1.8.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.8.1)

## [1.8.0] - 2026-05-25

- adds agent version tracking
- adds agent updates
- adds configuration for a bunch of timeouts etc of the runtime
- add Websocket heartbeat
- improve redirects when logged out
- Agent version management by @9SMTM6 in [#46](https://github.com/9SMTM6/shuthost/pull/46)
- Hotfix CI for now, improve remaining tests by @9SMTM6 in [#47](https://github.com/9SMTM6/shuthost/pull/47)
- Explicit host transitions, configurable and improved timeouts, updated deps by @9SMTM6 in [#50](https://github.com/9SMTM6/shuthost/pull/50)
- More push notifications, some fixes and refactors by @9SMTM6 in [#51](https://github.com/9SMTM6/shuthost/pull/51)
- Refactors and fixes by @9SMTM6 in [#53](https://github.com/9SMTM6/shuthost/pull/53)

[1.7.1...1.8.0](https://github.com/9SMTM6/shuthost/compare/1.7.1...1.8.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.8.0)

## [1.7.1] - 2026-04-11

- this fixes OIDC login, which was broken by the previous release in an unintended interaction between the serviceworker and the oidc endpoints

[1.7.0...1.7.1](https://github.com/9SMTM6/shuthost/compare/1.7.0...1.7.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.7.1)

## [1.7.0] - 2026-04-11

- push notifications, host detail UI, serviceworker, misc by @9SMTM6 in [#45](https://github.com/9SMTM6/shuthost/pull/45)

[1.6.6...1.7.0](https://github.com/9SMTM6/shuthost/compare/1.6.6...1.7.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.7.0)

## [1.6.6] - 2026-04-07

- this release just exists to avoid github pages breaking on the next push to main

[1.6.5...1.6.6](https://github.com/9SMTM6/shuthost/compare/1.6.5...1.6.6) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.6)

## [1.6.5] - 2026-04-06

- this release contains a bunch of under the hood changes mostly to the frontend. These changes are meant to unblock UI changes that are required for a satisfactory implementation of push notifications, and also the display of more information from e.g. push agents. I've been dogfooding most of these changes for a while now, time to see if other people spot issues
- Switch frontend to use solidjs by @9SMTM6 in [#43](https://github.com/9SMTM6/shuthost/pull/43)
- d2 diagrams by @9SMTM6 in [#44](https://github.com/9SMTM6/shuthost/pull/44)

[1.6.4...1.6.5](https://github.com/9SMTM6/shuthost/compare/1.6.4...1.6.5) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.5)

## [1.6.4] - 2026-03-22

- the WebUI will now redirect to login in more situation where it should, as well as show more errors in the UI
- this update fixes RUSTSEC-2026-0049 by updating dependencies

[1.6.3...1.6.4](https://github.com/9SMTM6/shuthost/compare/1.6.3...1.6.4) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.4)

## [1.6.3] - 2026-03-20

- this is a release that may, or may not, fix issues with pwsh scripts on windows.

[1.6.2...1.6.3](https://github.com/9SMTM6/shuthost/compare/1.6.2...1.6.3) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.3)

## [1.6.2] - 2026-03-20

- fix host_agent pwsh installer from coordinator
- add explicit InstallHelp option to installers, drop the saved snapshots of helptexts in favour of that
- defining a broadcast port that cant be bound on startup now results in an startup error

[1.6.1...1.6.2](https://github.com/9SMTM6/shuthost/compare/1.6.1...1.6.2) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.2)

## [1.6.1] - 2026-03-20

- this fixes a misinterpretation in the client scripts ci test, that broke the pipeline and prevented 1.6.0 from being released. As such, ithis is - hopefully - the first actual release fixing issue #36 ;-P.

[1.6.0...1.6.1](https://github.com/9SMTM6/shuthost/compare/1.6.0...1.6.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.6.1)

## [1.5.11] - 2026-02-15

- fixes the host-agent installer not properly dealing with commands with whitespaces
- furthermore updated the documentation about unraid to work with the current CLI options
- lots of refactors, including using css nesting and adding and fixing a bunch of new lints to rust
- more smaller documentation fixes

[1.5.10...1.5.11](https://github.com/9SMTM6/shuthost/compare/1.5.10...1.5.11) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.11)

## [1.5.10] - 2026-02-06

- this should (!) improve icon visibility (you may need to reinstall the PWA for this to take effect)
- remove gnu agents on linux. This makes agents on linux entirely statically linked, and thus more portable, and more importantly this avoids errors that endusers may need to deal with otherwise. We retain a gnu coordinator variant for now, since the coordinator links to more dependencies anyways, and with its usage of ssl etc may profit from libc security updated on the host system. Using gnu on such systems likely also improves performance, which isnt really relevant for the agent which doesnt do much at all.
- improve CLI argument parsing for both coordinator and agent, adding short aliases for flags etc.
- bunch of formatting and fixing self-inflicted issues ;-P

[1.5.9...1.5.10](https://github.com/9SMTM6/shuthost/compare/1.5.9...1.5.10) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.10)

## [1.5.9] - 2026-01-28

- fix a bunch of issues found in windows agents. Lets hope they work well now...

[1.5.8...1.5.9](https://github.com/9SMTM6/shuthost/compare/1.5.8...1.5.9) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.9)

## [1.5.8] - 2026-01-23

- lots of documentation improvements
- improved architecture diagrams and description by @9SMTM6 in [#26](https://github.com/9SMTM6/shuthost/pull/26)
- automatic dark mode for diagrams by @9SMTM6 in [#27](https://github.com/9SMTM6/shuthost/pull/27)
- Avoid layout shift by @9SMTM6 in [#28](https://github.com/9SMTM6/shuthost/pull/28)

[1.5.7...1.5.8](https://github.com/9SMTM6/shuthost/compare/1.5.7...1.5.8) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.8)

## [1.5.7] - 2026-01-20

- solve one more issue on windows
- solve issue introduced for the installer on all platforms

[1.5.6...1.5.7](https://github.com/9SMTM6/shuthost/compare/1.5.6...1.5.7) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.7)

## [1.5.6] - 2026-01-20

- fix a bunch of windows issues I only realized when finally testing self-extracting on that platform

[1.5.5...1.5.6](https://github.com/9SMTM6/shuthost/compare/1.5.5...1.5.6) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.6)

## [1.5.4] - 2026-01-20

- this should fix agent-only installs on windows

[1.5.3...1.5.4](https://github.com/9SMTM6/shuthost/compare/1.5.3...1.5.4) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.4)

## [1.5.3] - 2026-01-20

- release agent binaries for windows on arm
- hopefully fix gh pages deployment

[1.5.2...1.5.3](https://github.com/9SMTM6/shuthost/compare/1.5.2...1.5.3) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.3)

## [1.5.2] - 2026-01-20

- hopefully fix WOL implementations in direct_control scripts
- Collect coverage from container tests by @9SMTM6 in [#25](https://github.com/9SMTM6/shuthost/pull/25)

[1.5.1...1.5.2](https://github.com/9SMTM6/shuthost/compare/1.5.1...1.5.2) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.2)

## [1.5.1] - 2026-01-12

- address observed failures in installer scripts
- direct_control scripts attempt WOL to wake hosts, but testing that is difficult. In manual tests they did not seem to work, so we add a warning about that, and hope to address these issues in a following patch

[1.5.0...1.5.1](https://github.com/9SMTM6/shuthost/compare/1.5.0...1.5.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.1)

## [1.5.0] - 2026-01-11

- the scripts in the live-demo should now actually work
- Improved support for standalone agents by @9SMTM6 in [#22](https://github.com/9SMTM6/shuthost/pull/22)
- windows agents by @9SMTM6 in [#24](https://github.com/9SMTM6/shuthost/pull/24)

[1.4.15...1.5.0](https://github.com/9SMTM6/shuthost/compare/1.4.15...1.5.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.5.0)

## [1.4.15] - 2026-01-07

- fix header layout on very wide screens

[1.4.14...1.4.15](https://github.com/9SMTM6/shuthost/compare/1.4.14...1.4.15) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.15)

## [1.4.14] - 2026-01-07

- a bunch of fixes and improvements to the webui layout
- add gzip and deflate support for content serving and OIDC
- only add hostname 'subdomain' to client IDs to shorten names
- support alpine with installer (was already live since the installer is downloaded from main)
- pwsh scripts should now support unix too, if for some reason you wanted that. Though not all aspects are tested, so take it with a grain of salt
- a bunch of refactors

[1.4.13...1.4.14](https://github.com/9SMTM6/shuthost/compare/1.4.13...1.4.14) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.14)

## [1.4.13] - 2025-12-26

- we switched to a GPL 2 license. Since this project isnt a library but for endusers, this shouldn't block anyone from using this, and it more accurately reflects what I already implicitly expected from users, that they contribute back changes
- Use secrecy for improved secrets handling by @9SMTM6 in [#19](https://github.com/9SMTM6/shuthost/pull/19)
- License notices by @9SMTM6 in [#20](https://github.com/9SMTM6/shuthost/pull/20)
- Rework binary install by @9SMTM6 in [#21](https://github.com/9SMTM6/shuthost/pull/21)

[1.4.12...1.4.13](https://github.com/9SMTM6/shuthost/compare/1.4.12...1.4.13) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.13)

## [1.4.12] - 2025-12-06

- fixed recognition of env variable to provide config. This in turn fixes the docker container. Since that was already broken in the past I took the freedom of making a few technically breaking changes to bring the container in line with how the binary structures things.
- I've improved testing further to hopefully catch issues like the above earlier in the future

[1.4.11...1.4.12](https://github.com/9SMTM6/shuthost/compare/1.4.11...1.4.12) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.12)

## [1.4.11] - 2025-12-04

- add redirect to authentication page when session expired (beforehand you had to refresh manually)
- hide last used column on clients page if no db is enabled
- change the config location to ~/.config/shuthost_coordinator/config.toml, and move data (db) etc accordingly
- Installer file snapshots by @9SMTM6 in [#17](https://github.com/9SMTM6/shuthost/pull/17)
- Restrictive database permissions by @9SMTM6 in [#18](https://github.com/9SMTM6/shuthost/pull/18)

[1.4.10...1.4.11](https://github.com/9SMTM6/shuthost/compare/1.4.10...1.4.11) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.11)

## [1.4.10] - 2025-12-01

- Remove optional client ID comments from installer command texts
- Record and show client connection times by @9SMTM6 in [#15](https://github.com/9SMTM6/shuthost/pull/15)

[1.4.9...1.4.10](https://github.com/9SMTM6/shuthost/compare/1.4.9...1.4.10) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.10)

## [1.4.9] - 2025-11-29

- add js errors be displayed in webui
- hopefully fix automatic release process

[1.4.8...1.4.9](https://github.com/9SMTM6/shuthost/compare/1.4.8...1.4.9) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.9)

## [1.4.8] - 2025-11-29

- Include hostname in client ids, and improve documentation about the optional overwrite
- slightly harden CSP header
- refactors

[1.4.7...1.4.8](https://github.com/9SMTM6/shuthost/compare/1.4.7...1.4.8) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.8)

## [1.4.7] - 2025-11-17

- introduce caching with hash based busting

[1.4.6...1.4.7](https://github.com/9SMTM6/shuthost/compare/1.4.6...1.4.7) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.7)

## [1.4.6] - 2025-11-15

- this will hopefully fix the OIDC issues listed in the new FAQ
- this should properly redirect to the original page even for token login

[1.4.5...1.4.6](https://github.com/9SMTM6/shuthost/compare/1.4.5...1.4.6) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.6)

## [1.4.5] - 2025-11-13

- updated config example with small but significant changes
- finally fix pipeline so release process works - skipped a few versions in the process

[1.4.4...1.4.5](https://github.com/9SMTM6/shuthost/compare/1.4.4...1.4.5) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.5)

## [1.4.1] - 2025-11-13

- Installer now uses an extensively documented (and tested) config file for ease of use
- small improvements in the client installer outputs
- a bunch of documentation improvements

[1.4.0...1.4.1](https://github.com/9SMTM6/shuthost/compare/1.4.0...1.4.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.1)

## [1.4.0] - 2025-11-12

- Add windows client
- add build warnings
- fix filewatching missing some config changes on unix
- fix config for external auth exceptions not being shown due to lacking CSP signature for the generating JS
- more fixes for coverage testing
- include more of the dynamic fields in test snapshots
- improve CI tests, all by @9SMTM6 in [#14](https://github.com/9SMTM6/shuthost/pull/14)

[1.3.2...1.4.0](https://github.com/9SMTM6/shuthost/compare/1.3.2...1.4.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.4.0)

## [1.3.2] - 2025-11-07

- Reinstate PWA Installability, this was deactivated by mistake with incompatible icon purposes
- actually run coverage job in CI
- smaller improvements

[1.3.1...1.3.2](https://github.com/9SMTM6/shuthost/compare/1.3.1...1.3.2) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.3.2)

## [1.3.1] - 2025-10-31

- Rework WebUI template build, sharpen CSPs with generated buildtime hashes, fix some clippy lints by @9SMTM6 in [#12](https://github.com/9SMTM6/shuthost/pull/12)
- Nicer names in snapshots by changing the config in tests by @9SMTM6 in [#13](https://github.com/9SMTM6/shuthost/pull/13)

[1.3.0...1.3.1](https://github.com/9SMTM6/shuthost/compare/1.3.0...1.3.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.3.1)

## [1.3.0] - 2025-10-29

- Add database by @9SMTM6 in [#11](https://github.com/9SMTM6/shuthost/pull/11)
- fix :latest, :<branch>, :<tag> container images not being multiarch
- add coverage tests
- improve test coverage
- a bunch of smaller fixes

[1.2.5...1.3.0](https://github.com/9SMTM6/shuthost/compare/1.2.5...1.3.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.3.0)

## [1.2.5] - 2025-10-16

- Buncha fixes by @9SMTM6 in [#10](https://github.com/9SMTM6/shuthost/pull/10)

[1.2.4...1.2.5](https://github.com/9SMTM6/shuthost/compare/1.2.4...1.2.5) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.2.5)

## [1.2.4] - 2025-10-07

- Add visual regression and ARIA snapshot tests, and a few related improvements by @9SMTM6 in [#8](https://github.com/9SMTM6/shuthost/pull/8)
- VSCode Modern Dark/Light by @9SMTM6 in [#9](https://github.com/9SMTM6/shuthost/pull/9)

[1.2.3...1.2.4](https://github.com/9SMTM6/shuthost/compare/1.2.3...1.2.4) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.2.4)

## [1.2.3] - 2025-10-02

- Refactors and reworks by @9SMTM6 in [#7](https://github.com/9SMTM6/shuthost/pull/7)

[1.2.2...1.2.3](https://github.com/9SMTM6/shuthost/compare/1.2.2...1.2.3) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.2.3)

## [1.2.1] - 2025-09-21

- Improve code style by @9SMTM6 in [#5](https://github.com/9SMTM6/shuthost/pull/5)
- Improve OIDC documentation in the Readme by @9SMTM6 in [#6](https://github.com/9SMTM6/shuthost/pull/6)

[1.2.0...1.2.1](https://github.com/9SMTM6/shuthost/compare/1.2.0...1.2.1) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.2.1)

## [1.2.0] - 2025-09-21

- [Docs only] Correcting the name of the container. by @monksy in [#2](https://github.com/9SMTM6/shuthost/pull/2)
- Add integrated logins and TLS by @9SMTM6 in [#3](https://github.com/9SMTM6/shuthost/pull/3)
- @monksy made their first contribution in [#2](https://github.com/9SMTM6/shuthost/pull/2)

[1.1.0...1.2.0](https://github.com/9SMTM6/shuthost/compare/1.1.0...1.2.0) · [release page](https://github.com/9SMTM6/shuthost/releases/tag/1.2.0)
