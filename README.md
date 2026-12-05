# DOMINION branch4 — Stock DeepSeek Harness migration

User authorized a clean replacement of the entire branch4 frontend and backend by official DeepSeek Harness. Official Web and Desktop GUI are included upstream, so branch2 GUI is not copied.

Prior implementation removed from active tree. Prior HEAD retained in Git history: 9768dcd45103e7a3b0b9f72721f4bf937b423733. No user data deletion, force push, or changes to other branches.

Pinned release: dsh-v0.2.3-alpha.4; commit da0d9842537f4ce472691d53ad9467eaa5a0b0a8; expected source tree 7af730822488501dfada892ac749a314c2ee5547.

The import workflow fetches the pinned source and verifies the complete tree before committing. Source import is pending until the workflow successfully commits the `deepseek/` tree. This is not a build or runtime verification.
