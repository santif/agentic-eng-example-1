-module(workflow_ffi).
-export([sha256_hex/1]).

sha256_hex(Bin) when is_binary(Bin) ->
    Hash = crypto:hash(sha256, Bin),
    binary:encode_hex(Hash, lowercase).
