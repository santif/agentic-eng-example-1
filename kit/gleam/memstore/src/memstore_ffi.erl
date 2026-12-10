-module(memstore_ffi).
-export([start_cell/1, call_cell/2, stop_cell/1]).

start_cell(Initial) ->
    spawn(fun() -> loop(Initial) end).

loop(State) ->
    receive
        {call, Ref, From, Fun} ->
            {NextState, Reply} = Fun(State),
            From ! {Ref, Reply},
            loop(NextState);
        stop ->
            ok
    end.

call_cell(Pid, Fun) ->
    MRef = erlang:monitor(process, Pid),
    Ref = make_ref(),
    Pid ! {call, Ref, self(), Fun},
    receive
        {Ref, Reply} ->
            erlang:demonitor(MRef, [flush]),
            Reply;
        {'DOWN', MRef, process, Pid, Reason} ->
            erlang:error({memstore_cell_down, Reason})
    end.

stop_cell(Pid) ->
    Pid ! stop,
    nil.
