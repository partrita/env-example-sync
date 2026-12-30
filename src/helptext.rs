//! Verbatim argparse help and usage texts (generated from the v0.1.0 baseline at COLUMNS=80).
pub const TOP_HELP: &str = r##"usage: env-example-sync [-h] [--version] COMMAND ...

Compare and sync .env with .env.example without ever printing secret values,
and check that env keys used in code are documented.

positional arguments:
  COMMAND
    diff        list key drift between .env and .env.example (no values are
                printed)
    sync        preview or write an updated .env.example (dry-run unless
                --write)
    check-refs  find env keys used in code that are missing from .env.example
    version     print the version and exit

options:
  -h, --help    show this help message and exit
  --version     show program's version number and exit
"##;
pub const TOP_USAGE: &str = r##"usage: env-example-sync [-h] [--version] COMMAND ...
"##;

pub const DIFF_HELP: &str = r##"usage: env-example-sync diff [-h] [--format {text,json,markdown}]
                             [--fail-on-drift] [--output FILE]
                             [FILE ...]

Compare keys in .env and .env.example. Values are never printed — findings
show key names and inferred value types only. Exit 1 with --fail-on-drift when
drift exists.

positional arguments:
  FILE                  [.env] [.env.example]

options:
  -h, --help            show this help message and exit
  --format {text,json,markdown}
  --fail-on-drift       exit 1 when drift findings exist
  --output FILE         write the report to FILE
"##;
pub const DIFF_USAGE: &str = r##"usage: env-example-sync diff [-h] [--format {text,json,markdown}]
                             [--fail-on-drift] [--output FILE]
                             [FILE ...]
"##;

pub const SYNC_HELP: &str = r##"usage: env-example-sync sync [-h] [--write | --output FILE]
                             [--keep-comments | --no-keep-comments]
                             [--placeholder {auto,key,empty,angle}] [--prune]
                             [FILE ...]

Add keys missing from .env.example with placeholders and replace secret-
looking example values. Prints the generated .env.example to stdout (dry-run)
unless --write or --output is given.

positional arguments:
  FILE                  [.env] [.env.example]

options:
  -h, --help            show this help message and exit
  --write               update .env.example in place
  --output FILE         write the generated example to FILE
  --keep-comments, --no-keep-comments
                        keep comment lines from .env.example (default: on;
                        --no-keep-comments strips them)
  --placeholder {auto,key,empty,angle}
                        placeholder style for generated values: auto (infer
                        url/port/bool/token), key (YOUR_<KEY>), empty (""),
                        angle (<required>)
  --prune               drop keys that exist only in .env.example
"##;
pub const SYNC_USAGE: &str = r##"usage: env-example-sync sync [-h] [--write | --output FILE]
                             [--keep-comments | --no-keep-comments]
                             [--placeholder {auto,key,empty,angle}] [--prune]
                             [FILE ...]
"##;

pub const CHECK_REFS_HELP: &str = r##"usage: env-example-sync check-refs [-h] [--env FILE]
                                   [--format {text,json,markdown}]
                                   [--output FILE]
                                   [PATH]

Scan source files under PATH for os.getenv / process.env style references and
report keys missing from the env file (default: .env.example). Exit 1 when any
key is missing.

positional arguments:
  PATH                  file or directory (default: .)

options:
  -h, --help            show this help message and exit
  --env FILE            env file to check against
  --format {text,json,markdown}
  --output FILE         write the report to FILE
"##;
pub const CHECK_REFS_USAGE: &str = r##"usage: env-example-sync check-refs [-h] [--env FILE]
                                   [--format {text,json,markdown}]
                                   [--output FILE]
                                   [PATH]
"##;

pub const VERSION_HELP: &str = r##"usage: env-example-sync version [-h]

options:
  -h, --help  show this help message and exit
"##;
pub const VERSION_USAGE: &str = r##"usage: env-example-sync version [-h]
"##;
