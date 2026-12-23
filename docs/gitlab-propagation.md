## Variables passed into a component

A consumer often hands a component `$NAME` instead of a value (`target_tag: "$APP_VERSION-$CI_COMMIT_TAG"`).
Including a component replaces `$[[ inputs.x ]]` with the text of the input. The `$NAME` is copied
into the job unchanged and is expanded later, by whatever reads the place the component put it. Whether
a variable works as an input therefore depends on where the input ends up in the template, not on
the input itself. This was checked against our GitLab with the CI Lint API (`include_jobs=true`) and
with job logs of consumer pipelines:

| The input ends up in                    | Expanded by, when                     | Which variables                                                                                         | Seen in our pipelines                                                                                                                         |
| --------------------------------------- | ------------------------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `script`, `before_script`               | the job's shell, at runtime           | all, including dotenv reports of earlier jobs                                                           | a version computed in an earlier job, passed literally through two component levels, became the image and chart tag                           |
| job `variables:`                        | GitLab, then the runner and the shell | all                                                                                                     | the promote job logged the full joined reference with the tag expanded                                                                        |
| `image`, `services`                     | the runner, at job start              | the job's variables                                                                                     |                                                                                                                                               |
| `tags`, `resource_group`, `environment` | GitLab, when the job is created       | variables from the CI files, CI/CD settings, predefined; no dotenv                                      | `tags: $RUNNER` picked the runner; a `resource_group` built from `$CI_PIPELINE_IID` and a global variable was expanded                        |
| `rules:if`                              | GitLab, when the pipeline is created  | as above, compared as bare `$NAME` only ([details](ci-concept.md#variables-in-rulesif))                 | a rule on a global variable decided which job of a component was created                                                                      |
| `expand_vars` in the template           | GitLab, at include time               | predefined and unmasked project, group and instance variables                                           | `$CI_DEFAULT_BRANCH` was replaced with the branch name; a variable from the consumer's `variables:` stayed as text and the rule never matched |
| job name, `stage`                       | nobody                                | none                                                                                                    | a job was named `mirror-image-$SUFFIX` literally; `stage: $STAGE` was rejected (`chosen stage $STAGE does not exist`)                         |
| the component's `@version` in `include` | GitLab, at include time               | CI/CD settings, trigger/schedule/manual-run variables, a few predefined; not the CI files' `variables:` | `…/version@$REF` with a global `REF` was rejected (`…/version@' - content not found`)                                                         |

So a reference passed as `$NAME` can't be resolved from the merged configuration: CI Lint and the
pipeline editor's _Full configuration_ show the input substituted and `$NAME` still in it. The
resolved reference is in the job log. A variable that a job writes to a dotenv report reaches later jobs
(an earlier stage, or listed in `needs`), but only their scripts and variables, never a rule.

Variables can also flow the other way. A component's top-level `variables:` are merged into the
pipeline's global variables: they apply to every job, also the consumer's own (a consumer job could use
`$MAIN_BRANCH` defined by the component in its rule). If the consumer defines the same name at the top
level, the consumer's value wins, and the component's own jobs use it too: a consumer that set
`MAIN_BRANCH` differently made the component's branch rules match nothing, and the pipeline was empty.

When the same name is set in several places, the highest wins, in this order: variables entered for a manual job, pipeline variables (run
pipeline, schedule, API, trigger), project, group and instance CI/CD settings, dotenv reports of jobs
this job depends on, then the CI files (`rules:variables`, job `variables:`, `workflow:rules:variables`,
top-level `variables:`), then predefined variables.
