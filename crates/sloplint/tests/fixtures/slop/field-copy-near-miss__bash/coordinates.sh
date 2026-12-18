declare -A p=( [x]=3 [y]=4 [z]=8 [t]=12 [unit]=cm )
declare -A q=( [unit]=m )
declare -a v=( 3 4 8 12 )

declare -A spatial=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" )
declare -a indexed=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" )
declare -A arithmetic=( [x]="${v[x]}" [y]="${v[y]}" [z]="${v[z]}" [t]="${v[t]}" )
declare -A renamed=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [time]="${p[t]}" )
declare -A repeated=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" ['x']="${p[x]}" )
declare -A mixed=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" [unit]="${q[unit]}" )
declare -A sliced=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" [unit]="${p[unit]:0:1}" )
declare -A length=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${#p[t]}" )
declare -A decorated=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}$" )
declare -A dynamic=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [$key]="${p[$key]}" )
declare -A spaced=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[ t ]}" )
declare -A extra+=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" )
declare -A p=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" )

project() {
    local -a p=( 5 6 7 8 )
    local -A shadowed=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" )
}

unset p
declare -A stale=( [x]="${p[x]}" [y]="${p[y]}" [z]="${p[z]}" [t]="${p[t]}" )
