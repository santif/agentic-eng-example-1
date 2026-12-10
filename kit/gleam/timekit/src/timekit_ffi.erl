-module(timekit_ffi).
-export([now_unix_seconds/0, new_ref/1, get_ref/1, set_ref/2]).

now_unix_seconds() ->
    erlang:system_time(second).

new_ref(Initial) ->
    Tab = ets:new(timekit_clock, [set, public]),
    ets:insert(Tab, {value, Initial}),
    Tab.

get_ref(Tab) ->
    [{value, Val}] = ets:lookup(Tab, value),
    Val.

set_ref(Tab, Val) ->
    ets:insert(Tab, {value, Val}),
    nil.
