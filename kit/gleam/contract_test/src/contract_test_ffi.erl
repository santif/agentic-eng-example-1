-module(contract_test_ffi).
-export([json_equal/2]).

json_equal(ExpectedBin, ActualBin) when is_binary(ExpectedBin), is_binary(ActualBin) ->
    try
        Expected = json:decode(ExpectedBin),
        try
            Actual = json:decode(ActualBin),
            case Expected =:= Actual of
                true -> {ok, nil};
                false ->
                    Msg = iolist_to_binary(
                        io_lib:format(
                            "JSON mismatch~nexpected: ~ts~nactual:   ~ts",
                            [ExpectedBin, ActualBin]
                        )
                    ),
                    {error, Msg}
            end
        catch
            _:ReasonA ->
                MsgA = iolist_to_binary(io_lib:format("invalid actual JSON: ~p", [ReasonA])),
                {error, MsgA}
        end
    catch
        _:ReasonE ->
            MsgE = iolist_to_binary(io_lib:format("invalid expected JSON: ~p", [ReasonE])),
            {error, MsgE}
    end.
