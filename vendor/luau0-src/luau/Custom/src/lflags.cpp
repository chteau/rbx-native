#include "Luau/Common.h"

#include <string.h>

extern "C" int luau_setfflag(const char* name, int value)
{
    for (Luau::FValue<bool>* flag = Luau::FValue<bool>::list; flag; flag = flag->next)
    {
        if (strcmp(flag->name, name) == 0)
        {
            flag->value = value;
            return 1;
        }
    }
    return 0;
}

// rbx-native patch: reads a flag back, for DataModel:GetFastFlag and
// GetFastInt in the Command Bar. 1 when the flag exists.
extern "C" int luau_getfflag(const char* name, int* value)
{
    for (Luau::FValue<bool>* flag = Luau::FValue<bool>::list; flag; flag = flag->next)
    {
        if (strcmp(flag->name, name) == 0)
        {
            *value = flag->value;
            return 1;
        }
    }
    return 0;
}

extern "C" int luau_getfint(const char* name, int* value)
{
    for (Luau::FValue<int>* flag = Luau::FValue<int>::list; flag; flag = flag->next)
    {
        if (strcmp(flag->name, name) == 0)
        {
            *value = flag->value;
            return 1;
        }
    }
    return 0;
}
