exit() { echo survived; }
return() { echo kept; }
break() { echo kept; }
function continue { echo kept; }

if true; then exit 0; else echo go; fi
echo done

process_jobs() {
  for job in "$@"; do
    if [ "$job" = failed ]; then return 1; else echo good; fi
    if [ "$job" = done ]; then break; else echo waiting; fi
    if [ -z "$job" ]; then continue; else echo "$job"; fi
  done
}
