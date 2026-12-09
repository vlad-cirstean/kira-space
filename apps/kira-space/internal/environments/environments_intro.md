Kira Space's Environments module reads this folder. Each environment is a `<id>.environment.yaml` file.

Substitution:

- `{{name}}` in a request is replaced when it is sent, from the environment a collection reads and then from the collection's own variables. An environment variable wins over a collection variable of the same name.
- A collection reads one environment through its `environment` key: `off` (the default when absent), `active` (the environment marked active) or an environment id. `{{$name}}` is a dynamic value. An unknown name stays literal.

Secrets:

- Write a secret variable as `secret: ${secret:<name>}`. The file never holds the value.
- Set the value in Kira, under Api, Environments, Secrets. An unset secret fails the send and names the secret.

Ids:

- The file name is the stable environment id. Renaming it changes the id. Change `name` freely.
