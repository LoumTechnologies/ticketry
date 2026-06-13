Output docs/commits.gif

Set Shell "bash"
Set FontSize 14
Set Width 1200
Set Height 600
Set Theme "Dracula"
Set Padding 16

# Run setup silently (hidden from recording)
Hide
Type "bash docs/_vhs_setup.sh > /dev/null 2>&1"
Enter
Sleep 4s
Show

# cd and clear are fast enough that they read as setup, not as the main demo
Type "cd ~/ticketry-vhs-demo && clear"
Enter
Sleep 300ms

Type "ticketry commits task-1"
Sleep 500ms
Enter
Sleep 5s
