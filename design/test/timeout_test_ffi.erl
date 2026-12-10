-module(timeout_test_ffi).
-export([run_with_timeout/2]).

run_with_timeout(TimeoutMs, Fun) ->
    Parent = self(),
    Ref = make_ref(),
    Pid = spawn(fun() ->
        Res = Fun(),
        Parent ! {Ref, Res}
    end),
    receive
        {Ref, Res} -> {ok, Res}
    after TimeoutMs ->
        exit(Pid, kill),
        {error, <<"timed out (deadlock)">>}
    end.
