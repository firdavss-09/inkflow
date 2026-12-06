#ifndef RUNNER_UTILS_H_
#define RUNNER_UTILS_H_

#include <string>
#include <vector>

// Creates a console for the process, and redirects stdout and stderr to
// it. It also redirects stdin to the console.
void CreateAndAttachConsole();

// Returns the command line arguments as a vector of strings, excluding the
// first argument (the program name).
std::vector<std::string> GetCommandLineArguments();

// Enables full DPI support for the process, if available.
void EnableFullDpiSupportIfAvailable();

#endif  // RUNNER_UTILS_H_
