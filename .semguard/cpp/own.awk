# awk -v to=DIR -f own.awk FILE.i ...: takes the lines of the server's own files out of what the compiler
# made of them, and writes each to where it was in its file. So NAME.c:12 is DIR/NAME.c.cpp:12, and a macro
# stands there as what it means. The files of the system are left out, and a header is as the first file that
# reads it has it.
function finish(  name, n, out) {
  for (name in last) {
    out = to "/" name (name ~ /\.h$/ ? ".hpp" : ".cpp")
    for (n = 1; n <= last[name]; n++) print text[name, n] > out
    close(out)
    written[name] = 1
  }
  split("", last); split("", text); split("", from); split("", reading)
}
FNR == 1 { finish(); own = 0 }
# `# 12 "name" 1`: what follows is from line 12 of that file, which begins here if there is a 1.
/^# [0-9]+ "/ {
  at = $2; name = substr($3, 2, length($3) - 2); own = name !~ /[\/<]/ && !(name in written)
  if ($4 == 1) reading[name]++
  next
}
own {
  # A line comes in pieces if a macro of the system is in it, and once more if its file is read again.
  if ($0 !~ /^[ \t]*$/ && (!((name, at) in from) || from[name, at] == reading[name])) {
    text[name, at] = text[name, at] $0; from[name, at] = reading[name]
    if (at > last[name]) last[name] = at
  }
  at++
}
END { finish() }
