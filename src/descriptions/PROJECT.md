## PROJECT

#### Synopsis

- `PROJECT <org-name>/<project-name>`

#### Description

The command `PROJECT` marks the current Earthfile as belonging to the organization `<org-name>` and the project `<project-name>`.

{% hint style='danger' %}

##### Deprecated

`PROJECT` identified which EarthBuild Cloud project to fetch cloud-based secrets and build logs from. With the cloud integration removed, it **no longer has any effect** unless you use a custom secret command, and referencing it logs a deprecation warning.

We may remove it in a future release and are collecting feedback to help decide. Let us know how you use `PROJECT` in [this discussion](https://github.com/orgs/EarthBuild/discussions/708).

{% endhint %}

The `PROJECT` command can only be used in the `base` recipe and it applies to the entire Earthfile. The `PROJECT` command can never contain any `ARG`s that need expanding.

