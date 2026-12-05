# Replay

A replay object holds a sealed accepted result. Restoring it verifies the recovered bytes. A fresh execution makes a separate observation and can compare its result with that version.

## Recovery grants

The project-key grant is the default for confidential content. It works for a private note with no inputs. An explicit `high_entropy_inputs` grant lets another participant open a replay object if it holds every required input version. Choose that grant only for inputs suitable as key material. Short or predictable values can be guessed.

## When a Replay Object Is Created

An eligible adoption writes the sealed manifest and parts before advancing its Ledger head. An explicit `local_only` grant keeps the accepted snapshot local. An acquisition records how another participant can obtain the source.

## Opening a Version

`evidence update` resolves the selected revision and follows the stored grant. It uses the project key or verifies and uses the recorded input versions. Missing credentials or parts leave the protected content unavailable.

## The Wrong Bytes

Different input bytes cannot open an input-possession payload. Failed authentication leaves existing working files intact.

## Rebuilt Inputs

A participant may reconstruct an acquired input itself. When the reconstructed digest matches the required one, that input can be used for a possession grant. Git and peers supply the same manifests. The status distinguishes a recovered result from an observed execution.
