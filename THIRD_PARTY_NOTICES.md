# Third-party notices

Parts of Crucible are based on the following work. Libraries from crates.io are listed in `Cargo.lock`, those from Blood in `blood/package.lock`.

## RuneBench

`crates/claude` is based on `crates/agent-claude` of [RuneBench](https://github.com/MosesCommitsFraud/RuneBench) at commit `54df9930e6e0875d56f821ea9b60392a66e9e2c5`.

```text
MIT License

Copyright (c) 2026 Anomaly

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Lucide

The icons in `ui/theme/src/lucide.rs` and `ui/theme/assets/lucide.txt` come from [Lucide](https://github.com/lucide-icons/lucide) 0.564.0.

```text
ISC License

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2026 as part of Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2026.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

---

The MIT License (MIT) (for portions derived from Feather)

Copyright (c) 2013-2026 Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## T3 Code

The themes in `ui/theme/src/builtin.rs` come from `packages/shared/src/themePalettes.ts` of [T3 Code](https://github.com/pingdotgg/t3code) at commit `21ade2d3701`, converted from OKLCH to sRGB. How a theme is made from two colours in `ui/theme/src/generate.rs` and `ui/theme/src/oklch.rs`, the roles in `ui/theme/src/roles.rs` and the files with themes in `apps/desktop/src/themes/file.rs` follow `apps/web/src/themePalette.ts` at the same commit. `ui/theme/src/generate/expected.txt` is what that file gives.

How videos of the browser show keys and presses of the mouse in `apps/daemon/src/browser/input.js` and `record.js` follows `apps/desktop/src/preview/RecordingInput.ts` and `apps/web/src/browser/recordingCompositor.ts` at the same commit.

`crates/opencode` follows how `packages/provider-opencode` at the same commit drives the server of OpenCode 2. The code is new.

`crates/acp` follows how `packages/provider-acp`, `packages/provider-fx` and `packages/provider-kiro` at the same commit drive agents over the Agent Client Protocol, and `apps/server/src/provider/acp/Antigravity*.ts` for what Antigravity adds. What Grok Build adds follows `packages/provider-grok` as it was before commit `2576936451f`. The code is new. The recorded sessions in `crates/acp/fixtures` are shortened from those in `apps/server/testkit/fixtures`.

`crates/forge` follows how `packages/source-control-gitlab` at the same commit asks GitLab through `glab`. How it reads the rules of a branch and the work items of Azure DevOps follows `packages/source-control-azure-devops`. The code is new.

`crates/install` follows how `packages/provider-core/src/server/maintenanceResolver.ts` and the drivers of the providers at the same commit tell where a program came from and what updates it. The code is new.

`crates/pi` and `crates/muse` follow how `packages/provider-pi` and `packages/provider-muse` at the same commit drive Pi and Muse Code. The code is new, also that of the extension for Pi. The recorded sessions in their `fixtures` are shortened from those in `apps/server/testkit/fixtures`.

The roles of the colours in `ui/theme/src/tokens.rs`, the measures in `ui/theme/src/controls.rs` and the looks in `ui/kit/src/control.rs` and `ui/kit/src/mark.rs` follow `apps/web/src/index.css` and `apps/web/src/components/ui` at commit `21ade2d3701`. So do the filled signs of the states of a thread in `ui/theme/src/icons.rs` (`apps/web/src/components/Icons.tsx`), the colours of projects in `ui/theme/src/lib.rs` (`apps/web/src/projectIdentity.ts`) and the look of the sidebar in `apps/desktop/src/sidebar` (`apps/web/src/components/sidebar`, and that of DevBench at commit `1699841f`), the times a thread is snoozed for in `apps/desktop/src/snooze.rs` with their dialog (`CustomSnoozeDialog.tsx` there), the page of the settled threads in `apps/desktop/src/settled` (`components/settled` there), and the words of all of that in `ui/kit/src/texts.rs`.

How `apps/daemon/src/signing.rs` signs in to MCP servers follows `apps/server/src/mcp/McpClientOAuth.ts` at the same commit. The code is new.

What counts as a key in `crates/proto/src/pasted.rs`, and what the agent reads in its place, follow `packages/client-runtime/src/secretRequest.ts` at the same commit, and what `apps/desktop/src/pasted` shows about one `PastedSecretChips.tsx` and `AddSecretDialog.tsx` in `apps/web/src/components/chat`. The card in `apps/desktop/src/wishes` with which an agent asks for a secret follows `SecretRequestCard.tsx` there and the same `secretRequest.ts`, and its tool `request_secret` the one in `packages/contracts/src/orchestratorMcp.ts`. The code is new.

The names, keys and conditions of the shortcuts in `apps/desktop/src/shortcuts.rs` and the form of `keybindings.json` follow `packages/shared/src/keybindings.ts` at the same commit, the page that changes them follows `apps/web/src/components/settings/KeybindingsSettings.tsx`. The code is new.

The sounds in `apps/desktop/sounds` are `notification-completion.mp3` and `notification-input.mp3` from `apps/web/src/assets` at the same commit, converted to WAV. What is told of threads and when in `apps/desktop/src/notices.rs` follows `apps/web/src/components/ThreadNotificationCoordinator.tsx`, the look of `apps/desktop/src/toasts.rs` follows `apps/web/src/components/ui/toast.tsx`, and what the keys take that quit in `apps/desktop/src/quitting.rs` follows `packages/desktop-core/src/QuitHold.ts` and `apps/web/src/components/QuitHoldOverlay.tsx`, all as they are in DevBench at commit `1699841f`. The code is new.

```text
MIT License

Copyright (c) 2026 T3 Tools Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

When a newer program of an agent is installed by itself, in `apps/daemon/src/renewing.rs`, follows `apps/server/src/provider/ProviderAutoUpdate.ts` at the same commit. The code is new.

## DevBench

The colours of Crucible's own theme in `ui/theme/src/builtin.rs`, and how contrast and glass change the colours in `ui/theme/src/tokens.rs` and `ui/theme/src/controls.rs`, come from `packages/shared/src/themePalettes.ts` and `apps/web/src/index.css` of [DevBench](https://github.com/MosesCommitsFraud/DevBench) at commit `4f372a281c7`, which goes back to T3 Code. So do the measures, the words, the samples of the fonts in `apps/desktop/src/typefaces.rs` and the pictures in small of the page about how the window looks in `apps/desktop/src/settings/looks` (`apps/web/src/components/settings` and `packages/shared/src/themePreview.ts`). The page of the usage in `apps/desktop/src/usage` follows `apps/web/src/components/usage` in its measures, its words, its curves and how it adds up limits. The head of the window in `apps/desktop/src/header.rs` follows `apps/web/src/components/chat/ChatHeader.tsx`, and the terminals below the chat in `apps/desktop/src/terminals` follow `apps/web/src/components/ThreadTerminalDrawer.tsx` and `apps/web/src/terminalUiStateStore.ts` in their measures, their words and how they are split, both at commit `1699841f`. The card with the details of a thread in `apps/desktop/src/info.rs` and the folder beside it follows `apps/web/src/components/chat/ThreadDetailsPanel.tsx`, the files beside it and `apps/web/src/components/GitActionsControl.logic.ts` at the same commit. The panel beside the chat in `apps/desktop/src/tabs.rs` and the folder beside it follows `apps/web/src/components/RightPanelTabs.tsx`, `RightPanelSheet.tsx` and `preview/PreviewPanelShell.tsx` there and `apps/web/src/rightPanelStore.ts` in its measures, its words and which tab is shown when one closes. The command palette in `apps/desktop/src/palette` follows `apps/web/src/components/CommandPalette*.tsx`, `CommandPalette.logic.ts`, `ProjectFilePicker*` and `packages/shared/src/paletteSearch.ts` of T3 Code at commit `21ade2d3701` and of DevBench at commit `4f372a281c7` in its measures, its words, its order and how it ranks what fits. The page of the pull requests in `apps/desktop/src/pull_list` and the views kept of it in `apps/desktop/src/views.rs` follow `apps/web/src/components/pullRequest` and `packages/client-runtime/src/pullRequestQuery.ts` at commit `1699841f` in their measures, their words, the drawing where nothing is found, how they are grouped and sorted and what the search understands. What is asked of a machine over SSH, how its answers are read and how long something that was started there is shown in `apps/daemon/src/machines` follow `apps/server/src/machine` there. Which projects are one because they are the same repository, which of them stands for the others and what they are called together in `apps/desktop/src/alike.rs` follows `packages/client-runtime/src/state/projectGrouping.ts` and `apps/web/src/sidebarProjectGrouping.ts` there, and the choice of the computer in `apps/desktop/src/run_on.rs` follows `apps/web/src/components/BranchToolbarEnvironmentSelector.tsx`. How a project goes to one more computer in `apps/desktop/src/placing` and the file beside it, with the addresses it can be cloned from, follows `AddProjectToMachineDialog.tsx` beside it, `apps/web/src/lib/addProjectToMachine.ts` and `packages/shared/src/cloneUrl.ts` of T3 Code. The pictures to choose the icon of a project from in `apps/desktop/src/palette/pictures.rs` follow `ProjectFaviconPickerDialog.tsx` there, and the commands for worktrees in `apps/desktop/src/settings/agreed.rs` follow `ProjectWorktreeLayoutSettings.tsx`. The pages of HTML that agents draw in a chat (`apps/daemon/src/html.rs`, `apps/desktop/src/html.rs`, `ui/features/chat/src/page.rs`) follow `packages/shared/src/htmlRender.ts`, `apps/server/src/mcp/toolkits/html` and `apps/web/src/components/chat/HtmlRenderFrame.tsx` of T3 Code at commit `21ade2d3701` in their guide for agents, their variables, their colours and their measures, and `apps/daemon/src/html/base.css` comes from `packages/shared/src/htmlRender/base.css` there. How agents are added from the registry of those that speak the Agent Client Protocol in `apps/daemon/src/registry.rs` and `apps/desktop/src/settings/providers/adding` follows `apps/server/src/provider/acp` and `apps/web/src/components/settings/AddProviderInstanceDialog.tsx` of T3 Code in its steps, its words and what it refuses. The code is new, except for the signs of programs and of GitHub in `ui/theme/src/programs.rs`, which are from `apps/web/src/components/Icons.tsx` and `packages/source-control-github` there.

The other words that the search of the settings finds a line by in `apps/desktop/src/settings/search/terms.rs`, and how it ranks what it finds, come from `apps/web/src/components/settings/settingsSearch.ts` of DevBench at commit `4f372a281c7`, which goes back to T3 Code.

The list of recent threads in `apps/desktop/src/recent.rs` follows `apps/web/src/components/recentThreads` of T3 Code at commit `21ade2d3701` in its measures, its order and what the keys do.

The page of the first start in `apps/desktop/src/start` follows `apps/web/src/components/onboarding/WelcomePage.tsx` and `apps/web/src/onboarding` of DevBench at commit `4f372a281c7` in its measures, its words and what it suggests, and which conversations of the agents are brought in and what is left out of them in `crates/agent/src/past.rs`, `crates/claude/src/past.rs`, `crates/codex/src/past.rs` and `apps/daemon/src/past.rs` follow its `apps/server/src/project/AgentSessionImporter.ts` and `AgentSessionScanner.ts`.

How a goal is asked for, held and shown in `crates/codex/src/goal.rs`, `crates/claude/src/goal.rs` and `apps/desktop/src/goal.rs` follows `apps/server/src/orchestration-v2/Adapters` and `apps/web/src/components/chat` of T3 Code at commit `21ade2d3701` in its order and its words.

How a folder of Codex shares everything but the login with another one in `crates/codex/src/shadow.rs` follows `apps/server/src/provider/Drivers/CodexHomeLayout.ts` of DevBench at the same commit: what is shared, what stays apart and what is refused.

How sounds, films, fonts, PDFs, notebooks, pages of HTML and images are shown among the files in `apps/desktop/src/previews.rs`, the folder beside it, `ui/features/files/src/image.rs` and `ui/features/files/src/notebook.rs` follows `AudioPreview.tsx`, `FontViewer.tsx`, `PdfViewer.tsx`, `NotebookPreview.tsx`, `extendedDocumentPreview.ts`, `PreviewImageContent.tsx` and `FilePreviewPanel.tsx` in `apps/web/src/components/files` of DevBench at commit `4f372a281c7` in their measures, their words, their limits and how notebooks are read.

How files with one record per line are shown as a table in `ui/features/files/src/table.rs` follows `apps/web/src/components/files/VirtualTablePreview.tsx` and `packages/shared/src/delimitedPreview.ts`, and the dialog for the actions of a project in `apps/desktop/src/actions/view.rs` follows `apps/web/src/components/ProjectScriptsControl.tsx`, both of DevBench at commit `1699841f`.

The update of everything in `apps/desktop/src/everything` follows `SidebarUpdatePill.tsx`, `SidebarUpdateCapsule.tsx`, `UpdateEverythingDialog.tsx`, `updateEverything.logic.ts` and `updateEverythingRun.tsx` in `apps/web/src/components/sidebar` of DevBench at commit `4f372a281c7`: what the button, the dialog and the capsule show and say, how long the app waits before it starts anew, and what the next window goes on with.

The buttons for case, whole words and regular expressions and the line that counts what was found in `ui/features/files/src/contents.rs` follow `apps/web/src/components/search/ProjectContentSearchDialog.tsx` of DevBench at commit `4f372a281c7`.

How names and numbers are completed in comments on pull requests in `apps/desktop/src/suggest` follows `apps/web/src/components/pullRequest/PullRequestMarkdownTextarea.tsx` of DevBench at the same commit: which words are completed, what is offered and its words.

The guides through pull requests come from DevBench at commit `4f372a281c7`: what a model is told and how its answer is put in order in `apps/daemon/src/writing/guide.rs` and `apps/daemon/src/writing/guide/shape.rs` (`apps/server/src/pullRequest/pullRequestReviewGuideInput.ts`, `pullRequestReviewGuideNormalize.ts` and `PullRequestReviewGuideService.ts`), and the measures, the words and the way through the stops in `apps/desktop/src/guides.rs`, `apps/desktop/src/pull_page/guide` and `ui/features/diff/src/pieces.rs` (`apps/web/src/components/pullRequest/guide` and `packages/client-runtime/src/reviewGuideTour.ts`).

A pull request beside that page, in `apps/desktop/src/pull_page`, follows the files next to it (`apps/web/src/components/pullRequest`) at commit `1699841f`, which also say what an agent is told about it (`pullRequestDetail.logic.ts`) and how the part of a log is found where a check failed (`pullRequestCheckLog.logic.ts`).

When who works for a thread, its pull request and changes open beside the chat by themselves, in `apps/desktop/src/tabs/eager.rs`, follows `apps/web/src/hooks/useProactivePanels.ts` there at commit `1699841f`.

What a thread's row in the sidebar shows and where, in `apps/desktop/src/sidebar/layout.rs`, `apps/desktop/src/sidebar/parts.rs` and `apps/desktop/src/settings/looks/rows`, follows `packages/client-runtime/src/threadRowLayout.ts`, `apps/web/src/components/sidebar/SidebarThreadRow.tsx`, and `SidebarRowLayoutRow.tsx` and `sidebarRowPreviewThreads.ts` in `apps/web/src/components/settings` there at commit `4f372a28`. The titles and branches of its sample threads come from there too.

The order of the card with the details of a thread, in `apps/desktop/src/info/order.rs` and `apps/desktop/src/info/blocks.rs`, follows `threadDetailsItems.ts` and `ThreadDetailsBlocks.tsx` in `apps/web/src/components/chat` there at commit `4f372a28`.

The steps that publish a repository in `apps/desktop/src/publish` follow `apps/web/src/components/GitActionsControl.tsx` at commit `1699841f`.

The page of the issues in `apps/desktop/src/issue_list`, one of them beside it in `apps/desktop/src/issue_page` and what both share with a pull request in `apps/desktop/src/desk` follow `apps/web/src/components/issue` at the same commit in their measures, their words, how issues are grouped and what an agent is told about one (`issueChatContext.ts`). Both lists beside a chat, in `apps/desktop/src/tabs/lists.rs`, follow `apps/web/src/components/ProjectListPanel.tsx`. The code is new.

The editor of themes in `apps/desktop/src/themes` follows the same folder in its measures, its words, which colours it offers and how it puts a light and a dark theme of one name together (`ThemeEditorPanel.tsx`, `ThemeColorPicker.tsx` and `components/ui/color-picker.tsx` there). So does the dialog that adds themes in `apps/desktop/src/themes/adding` (`ThemeImportDialog.tsx`). The search for themes in `apps/desktop/src/themes/search.rs` and the folder beside it follows `ThemeSearchSection.tsx` and, in what it asks, which licences it takes and what it checks before it installs something, `apps/web/src/openVsxThemes.ts`. The card of themes that belong together in `apps/desktop/src/settings/looks/variants.rs` and the question before some of them go in `apps/desktop/src/themes/collections.rs` are those of `ThemeSettings.tsx`. How a theme of VS Code becomes one of Crucible in `ui/theme/src/vscode.rs`, `apps/desktop/src/themes/vscode.rs` and `apps/desktop/src/themes/names.rs` follows `apps/web/src/vscodeThemeImport.ts`; `ui/theme/src/vscode/expected.txt` is what that file gives.

The browser beside the chat in `apps/desktop/src/browser` follows `apps/web/src/components/preview` and `apps/web/src/browser` in its measures, its words, its list of devices and what counts as an address. Where the browser above the chat in `apps/desktop/src/floating` stands and how it is resized follows `ThreadPreviewMiniPlayer.tsx` and `previewMiniPlayerLayout.ts` there. The sign that turns a page in `ui/theme/src/icons.rs` is `ScreenRotationIcon.tsx` there. The scripts `guard_choices.js`, `offer_choices.js`, `choose.js`, `copies.js` and `record.js` in `apps/daemon/src/browser` come from `apps/server/src/browser/ServerBrowserPage.ts`.

The page of the agents in `apps/desktop/src/settings/providers` follows `ProviderSettingsPanel.tsx` and the files beside it in the same folder, at commit `1699841f`, in its measures and its words. The letters on the logo of an account in `apps/desktop/src/emblem.rs` follow `ProviderInstanceIcon.tsx` and `providerInstanceDisplay.ts` there. So does the page of the MCP servers in `apps/desktop/src/settings/tools` with `ToolsSettingsPanel.tsx`, `McpServerDialog.tsx` and `mcpServerForm.logic.ts`. Which settings of the agents `apps/daemon/src/setups/found.rs` reads, and what it takes from them, follows `AgentMcpServers.ts` and `resolveAgentTools.ts` there. The code is new.

The page of the environments in `apps/desktop/src/environments` follows `apps/web/src/components/settings` (`ConnectionsSettings.tsx`, `EnvironmentsMap.tsx`, `environmentsMap.logic.ts`) at the same commit: the measures of the map, how it is fitted, its words, the list and the dialog that adds one, and (from `LoadBalancingSettings.tsx` and `packages/client-runtime/src/load-balancing.ts`) how new threads are spread over them. How far an update of one is and what is said about it follows `apps/web/src/components/ServerUpdateAction.tsx` of T3 Code. So does the page about remote access in `apps/desktop/src/access.rs`. The pictures of a mini PC and a workstation in `ui/theme/src/icons.rs` are those of `EnvironmentMachineIcon.tsx`. The second half of the sentence above the settings in `apps/desktop/src/settings/across.rs` is that of `SettingsScopeSentence.tsx`. When a computer counts as short of memory, room or processors in `apps/daemon/src/strain.rs` follows `apps/server/src/resourceTelemetry/HostResources.ts` of T3 Code, and how that is told and put away in `apps/desktop/src/strain.rs` follows `apps/web/src/components/sidebar/SidebarHostPressureWarning.tsx` and `packages/client-runtime/src/hostPressureDismissals.ts` there.

That a thread goes to another computer once its turn has ended in `apps/desktop/src/handing/later.rs` follows `apps/web/src/components/chat/ThreadHandoffBanner.tsx` and `ThreadHandoffDialog.tsx` of DevBench at commit `4f372a281c7`: when it goes, what keeps it here and the words.

Why a computer cannot be reached in `apps/desktop/src/environments/diagnosis.rs` follows `packages/client-runtime/src/connection/diagnosis.ts` and `apps/web/src/components/settings/ConnectionDiagnosisDetails.tsx` of DevBench at commit `4f372a281c7` in how it is laid out, what is copied and its words. The steps of the way are those of SSH.

The ports of other computers in `crates/client/src/forward.rs`, `apps/desktop/src/forwards.rs` and `apps/desktop/src/palette/ports.rs` follow `apps/desktop/src/preview/LoopbackTunnel.ts`, `apps/web/src/state/portForwards.ts`, `CommandPalettePortForwardItems.tsx` and `ThreadServersPanel.tsx` of T3 Code at commit `21ade2d3701`: that a way which leads back to this computer is noticed, which port is taken here, where one begins and ends them, and their words.

When the keys take back what was put away last instead of what was written, and how that is said at the foot of the list, in `apps/desktop/src/sidebar/notice.rs` follows `apps/web/src/hooks/showThreadUndoNotice.ts` and `apps/web/src/components/sidebar/SidebarThreadUndoNotice.tsx` there, and the dialog that moves a thread to another project in `apps/desktop/src/moving/project.rs` follows `apps/web/src/components/chat/ThreadWorkspaceDialog.tsx` in its words and its measures.

Which files and pages have tabs beside a chat in `apps/desktop/src/files.rs` and `apps/desktop/src/browser/pages.rs`, and which closed tabs open again in `apps/desktop/src/tabs/closed.rs`, follow `apps/web/src/rightPanelStore.ts`, `apps/web/src/closedViewStore.ts` and `apps/web/src/reopenClosedView.ts` there.

What the card with the details of a thread says about its pull request in `apps/desktop/src/info/pull.rs`, how much of the card is shown in `apps/desktop/src/info/fit.rs`, and where a branch leads in `apps/desktop/src/choice.rs` and `apps/daemon/src/engine.rs`, follow `apps/web/src/components/chat/ThreadDetailsPrRow.tsx`, `apps/web/src/components/pullRequest/PullRequestChecksPopover.tsx`, `apps/web/src/components/chat/threadDetailsCardLayout.ts` and `apps/web/src/components/BranchToolbar.logic.ts` there.

The page of the machines and their place in the sidebar in `apps/desktop/src/hosts` follow `apps/web/src/components/machines`, `settings/MachinesSettings.tsx` and `sidebar/SidebarMachines.tsx` at the same commit in their measures and their words, and the choice of where to work in `apps/desktop/src/work_on.rs` follows `WorkOnSelector.tsx` and `workOn.logic.ts`. The tools for agents in `apps/daemon/src/machines` and what an agent is told about where to work follow `apps/server/src/machine` there. The sign of Windows in `ui/theme/src/icons.rs` is that of `Icons.tsx`.

The bars for the effort in `apps/desktop/src/picker.rs` and the small window in `apps/desktop/src/sliding.rs` follow `EffortGlyph.tsx` and `PanelAnimationsPreview.tsx` there. The list below a field in `ui/kit/src/dropdown.rs` has the measures of `ui/select.tsx` there. The page about archived threads in `apps/desktop/src/settings/archive.rs` follows `ArchivedThreadsPanel.tsx` there at the same commit.

The page about source control in `apps/desktop/src/settings/forges.rs` and the folder beside it follows `SourceControlSettings.tsx`, `SourceControlTokenSettings.tsx`, `SourceControlAccountSettings.tsx`, `SourceControlHostSettings.tsx` and `RedactedSensitiveText.tsx` in `apps/web/src/components/settings` at the same commit, in its measures and its words, and `packages/source-control-*` in what it says about each server. The marks in `ui/theme/src/marks.rs` are drawn as in `packages/source-control-*/src/shared/icon.ts` and `apps/web/src/components/Icons.tsx`. The mark of Azure DevOps comes from there from [selfhst/icons](https://github.com/selfhst/icons/blob/main/svg/azure-devops.svg), under the [Creative Commons Attribution 4.0 International License](https://creativecommons.org/licenses/by/4.0/); its form is unchanged. Git, Jujutsu, GitHub, GitLab and Azure DevOps and their marks belong to their owners. They only name the service that is meant.

What a model is told that writes short texts in `apps/daemon/src/writing`, how its answers are cleaned and which one is taken follow `packages/provider-core/src/server` (`textGenerationPrompts.ts`, `textGenerationUtils.ts`, `threadTitleContext.ts`), `apps/server/src/textGeneration`, `apps/server/src/git/GitManager.ts` and `packages/shared/src/git.ts` at the same commit, shortened where Crucible has nothing like it. Where the form of a pull request is looked for in `crates/git/src/template.rs` follows `packages/source-control-github` and its neighbours there. How the programs are started for that in `crates/claude/src/question.rs`, `crates/codex/src/question.rs` and `crates/opencode/src/question.rs` follows the files there and in `packages/provider-opencode`.

How new threads that were not sent are listed in `apps/desktop/src/unsent.rs` and `apps/desktop/src/sidebar/unsent.rs` follows `apps/web/src/components/sidebar/SidebarDraftBlock.tsx`, `apps/web/src/hooks/useHandleNewThread.ts` and `apps/web/src/components/threadActionMenu.logic.ts` at the same commit.

```text
MIT License

Copyright (c) 2026 Moritz Schäfer
Copyright (c) 2026 T3 Tools Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

How the icon of a page is found and drawn in `apps/daemon/src/browser/icon.rs` and `icon.js` follows `apps/desktop/src/preview/FaviconCapture.ts` and `rasterizeFavicon.js` of T3 Code at commit `21ade2d3701`, and the recent searches in `apps/desktop/src/sidebar/scope.rs` follow `apps/web/src/components/sidebar/SidebarThreadHeader.tsx` of DevBench at commit `1699841f`. The code is new.

What a page of its own size is dragged by in `apps/desktop/src/browser/edges.rs` follows `BrowserViewportResizeHandles.tsx`, `useBrowserViewportResize.ts` and `browserViewportLayout.ts` in `apps/web/src/browser` of T3 Code at commit `21ade2d3701` in its measures, its steps and its words.

How a new zoom is said in `apps/desktop/src/browser/zoom.rs`, and the button for pictures and recordings of a page in `apps/desktop/src/browser/taken.rs` with its words, follow `ZoomIndicator.tsx`, `PreviewChromeRow.tsx` and `PreviewView.tsx` in `apps/web/src/components/preview` of T3 Code at commit `21ade2d3701`. The code is new.

Which computers the list shows in `apps/desktop/src/sidebar/scope/computers.rs`, and what stands at the end of a project in the same menu in `apps/desktop/src/sidebar/scope/ends.rs`, follow `SidebarEnvironmentFilter.tsx` and `SidebarProjectScopeMenu.tsx` in `apps/web/src/components/sidebar` and `ProjectEnvironmentBadge.tsx`, `ProjectComboboxRow.tsx` and `ProjectPinButton.tsx` in `apps/web/src/components` of T3 Code at commit `21ade2d3701`. The code is new.

The kinds of callouts, their signs and colours in `ui/features/chat/src/callout.rs` follow `apps/web/src/components/ChatMarkdown.tsx`, `apps/web/src/markdown/wordsHast.ts` and `packages/shared/src/markdownGithubAlerts.ts` of DevBench at commit `1699841f`. The code is new.

## refined-t3code

The lists of pull requests and of issues in `apps/desktop/src/pull_list`, `apps/desktop/src/issue_list` and `apps/desktop/src/views.rs`, and the pages of one of them in `apps/desktop/src/pull_page`, `apps/desktop/src/issue_page` and `apps/desktop/src/desk` (`rail.rs`, `talk.rs`) follow `apps/web/src/components/pullRequest` and `apps/web/src/components/issue` of [refined-t3code](https://github.com/giovaborgogno/refined-t3code), a fork of T3 Code, at commit `5f81959e770ea85cf9c660131e473fddccc5c11b`, in what stands on them, where, and in their measures: the lines and their order of signs (`PullRequestRow.tsx`, `PullRequestsColumn.tsx`, `PullRequestListFilters.tsx`, `pullRequestPresentation.tsx`), the name whose beginning is quieter, what stands at the right of a page (`PullRequestDetailLayout.tsx`, `PullRequestSummaryRail.tsx`), what happened between the comments (`PullRequestActivityEvent.tsx`, `pullRequestDetail.logic.ts`) and the field below them (`PullRequestComposer.tsx`). The tabs without a groove in `ui/kit/src/segments.rs` have their measures from there. The code is new.

```text
MIT License

Copyright (c) 2026 T3 Tools Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## OpenCode

The view of what fills an agent's context, in `apps/desktop/src/context.rs` and `ui/features/chat/src/filling.rs`, follows the one of [OpenCode](https://github.com/anomalyco/opencode) at commit `a5dcc7b5`: `packages/desktop/plugins/context` and `packages/core/src/session/context-usage.ts`.

```text
MIT License

Copyright (c) 2025 opencode
Copyright (c) 2026 Anomaly

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pierre theme

The colours for code and changes in `ui/theme/src/palette.rs` are based on [`@pierre/theme`](https://github.com/pierrecomputer/pierre) 2.1.0 under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt). Some of them are darker or lighter here for contrast. Its notice:

> This theme was built on top of [GitHub's Visual Studio Code Theme](https://github.com/primer/github-vscode-theme), reusing its technique and build tooling, which we have since iterated on for more specific language tokens.

```text
MIT License

Copyright (c) 2020 Primer

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pierre diffs

The signs for what happened to a file and for lines left out in `ui/theme/src/pierre.rs` come from [`@pierre/diffs`](https://github.com/pierrecomputer/pierre) 1.7.0-beta.4, Copyright 2025 Pierre Computer Company, under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt). How the colours of changes are mixed in `ui/theme/src/shades.rs` and how their rows are laid out in `ui/features/diff` follow its stylesheet, with the changes T3 Code and DevBench made to it.

## Pierre trees

The signs for kinds of files in `ui/theme/src/filetypes.rs`, and which file gets which, come from [`@pierre/trees`](https://github.com/pierrecomputer/pierre) 1.0.0, Copyright 2025 Pierre Computer Company, under the [Apache License 2.0](ui/theme/assets/licenses/Apache-2.0.txt), with the additions of T3 Code in `packages/shared/src/fileTreeIcons.ts` at commit `21ade2d3701`. Among those are icons of Lucide (see above), of Pierre VS Code Icons 0.0.10 under the MIT License and of [Simple Icons](https://github.com/simple-icons/simple-icons) under CC0. The shapes are unchanged, only their colours are set by Crucible. Logos of languages and tools are trademarks of their owners and only say which kind of file is meant.

## Fonts

OpenMono is included as published, Inter in the files that Rune comes with. Both are under the SIL Open Font License 1.1.

| Font | Version | Copyright | License |
|---|---|---|---|
| Inter | 4.001 | © 2016 The Inter Project Authors (https://github.com/rsms/inter) | [OFL 1.1](ui/theme/assets/fonts/Inter-OFL.txt) |
| OpenMono | 1.002 | © 2015-2026 Renzhi Li, © 2025 Ahmed Hatem, © 2026 Anomaly | [OFL 1.1](ui/theme/assets/fonts/OpenMono-OFL.txt) |

Rune brings another as a fallback, under the same license:

| Font | Copyright |
|---|---|
| IBM Plex Mono | © 2017 IBM Corp. with Reserved Font Name "Plex" |
| KaTeX, 20 faces for formulas | © 2009-2010 Design Science, Inc., © 2014-2018 Khan Academy, with Reserved Font Names "KaTeX_*" |

That files of a thread on another computer are shown like those here in `apps/desktop/src/afar.rs` and `apps/desktop/src/previews/afar.rs` follows `apps/web/src/components/files/FilePreviewPanel.tsx` and `useFileDownload.ts` of DevBench at commit `4f372a281c7`. How they get here is Crucible's own.

That the actions a repository declares are offered for taking over in `apps/desktop/src/settings/projects.rs` and `apps/desktop/src/info/place.rs` follows `apps/web/src/components/settings/ProjectActionsSettings.tsx` and `ProjectScriptsControl.tsx` of DevBench at commit `4f372a281c7`. The file and how it is read are Crucible's own.

## Formulas

What draws formulas comes with Rune as a module that runs in a sandbox. It holds [RaTeX](https://github.com/erweixin/RaTeX) 0.1.16 under the MIT License and `unicode-normalization` 0.1.26 under the MIT License or Apache License 2.0, and the Unicode License v3.

## Cloudbreaker

The two themes of that name come from [Cloudbreaker](https://github.com/Haaris-7/Cloudbreaker) at commit `bdb888136173f90d7084ef5f7fcf15a57aea96a9`: their colours in `ui/theme/src/builtin.rs`, how the parts of the window lie on the picture in `ui/theme/src/scene.rs`, which the other themes with a picture share, and the picture `ui/theme/assets/scenes/cloudbreaker.png`. The picture is `themes/cloudbreaker-evening.png` with one point for each of its blocks of five by five, which loses nothing. The repository does not say which photograph it was made from.

```text
MIT License

Copyright (c) 2026 Haaris-7

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Pictures of the themes

The other pictures in `ui/theme/assets/scenes` are drawn by `tools/scenes.py` from these photographs, in few colours and coarse points like the one of Cloudbreaker. All of them are in the public domain or given to it with [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). NASA, ESA, CSA and STScI do not endorse Crucible.

| Picture | Photograph | By | Licence |
| --- | --- | --- | --- |
| `alpenglow.png` | [Matterhorn sunset 2016 (Unsplash)](https://commons.wikimedia.org/wiki/File:Matterhorn_sunset_2016_%28Unsplash%29.jpg) | Sam Ferrara | CC0 1.0 |
| `ember.png` | [Sunset in the mountains (Unsplash)](https://commons.wikimedia.org/wiki/File:Sunset_in_the_mountains_%28Unsplash%29.jpg) | Sergey Pesterev | CC0 1.0 |
| `rose.png` | [Altmünster - Pink mountain sunset](https://commons.wikimedia.org/wiki/File:Altm%C3%BCnster_-_Pink_mountain_sunset.jpg) | simon | CC0 1.0 |
| `iris.png` | [Mountain Sunset (Unsplash)](https://commons.wikimedia.org/wiki/File:Mountain_Sunset_%28Unsplash%29.jpg) | Andy Matthews | CC0 1.0 |
| `aurora.png` | [Northern Lights above Iceland (Unsplash)](https://commons.wikimedia.org/wiki/File:Northern_Lights_above_Iceland_%28Unsplash%29.jpg) | Vincent Guth | CC0 1.0 |
| `grove.png` | [Misty coniferous forest on a slope (Unsplash)](https://commons.wikimedia.org/wiki/File:Misty_coniferous_forest_on_a_slope_%28Unsplash%29.jpg) | Jon Flobrant | CC0 1.0 |
| `graphite.png` | [Misty morning mountain (Unsplash)](https://commons.wikimedia.org/wiki/File:Misty_morning_mountain_%28Unsplash%29.jpg) | Jesse Orrico | CC0 1.0 |
| `carina.png` | [NASA’s Webb Reveals Cosmic Cliffs, Glittering Landscape of Star Birth](https://commons.wikimedia.org/wiki/File:NASA%E2%80%99s_Webb_Reveals_Cosmic_Cliffs%2C_Glittering_Landscape_of_Star_Birth.jpg) | NASA, ESA, CSA and STScI | public domain |
| `andromeda.png` | [Andromeda Galaxy Composite](https://commons.wikimedia.org/wiki/File:Andromeda_Galaxy_Composite.jpg) | NASA/JPL-Caltech/K. Gordon (University of Arizona) | public domain |
| `keyhole.png` | [Keyhole Nebula - Hubble 1999](https://commons.wikimedia.org/wiki/File:Keyhole_Nebula_-_Hubble_1999.jpg) | NASA, The Hubble Heritage Team (AURA/STScI) | public domain |

## Kladde

`apps/desktop/src/field/inline.rs` comes from `crates/composer` of [Kladde](https://github.com/MosesCommitsFraud/kladde-gpui) at commit `1e32051`. That repository belongs to the author of Crucible and has no licence file of its own. It reads marks as the composer of T3 Code does, whose licence is above.

## Logos of the agents

The logos of Claude, OpenAI, Anthropic, OpenRouter, Ollama, OpenCode, fx, Grok, Kiro, Antigravity, Pi and Meta in `ui/theme/src/icons.rs` are trademarks of their owners. Crucible shows them only to say which agent or service is meant. It belongs to none of them and is not endorsed by them. The outlines are those of [Simple Icons](https://github.com/simple-icons/simple-icons) (CC0 1.0) for Claude, OpenAI, Anthropic, OpenRouter and Ollama, and of [Lobe Icons](https://github.com/lobehub/lobe-icons) (MIT, Copyright (c) 2023 LobeHub) for OpenCode and Antigravity. The sign of 1Password in `ui/theme/src/programs.rs` is a trademark of AgileBits, is only shown for its accounts, and comes from Simple Icons as DevBench has it. Those of fx, Grok, Kiro, Pi and Meta come from T3 Code, scaled to the size of the others. The penguin of Linux in the same file is that of Simple Icons too, and stands for a computer with Linux.

## unicode-width

The table in `blood/src/widths.blood` is made from [unicode-width](https://github.com/unicode-rs/unicode-width) 0.2.3, which is under the MIT License or Apache License 2.0.

```text
Copyright (c) 2015 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```
